//! 系统瘦身条目的测量与引导。
//!
//! 硬约束：**清理与开关类命令一律不执行**——powercfg / StartComponentCleanup
//! 只出现在 Guide 字段（官方命令原文，用户复制后自行执行）。唯一执行的命令是
//! DISM 的 `/AnalyzeComponentStore`——只读分析，不修改系统状态。

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ItemId {
    Hibernation,
    Pagefile,
    WinSxS,
    Wsl2Vhdx,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: ItemId,
    pub name: String,
    pub description: String,
    pub warning: String,
    #[serde(rename = "sizeBytes", default)]
    pub size_bytes: i64,
    #[serde(rename = "statusText")]
    pub status_text: String,
    /// 官方命令原文（measure_only 语义：只复制不执行）。
    pub guide: String,
    /// 为 true 表示后台分析中（仅 winsxs）。
    pub analyzing: bool,
    /// 发现的虚拟磁盘清单（wsl2vhdx 条目，其余为空）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vhds: Vec<VhdDisk>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VhdDisk {
    pub path: String,
    #[serde(rename = "sizeBytes")]
    pub size_bytes: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WinSxSResult {
    pub ok: bool,
    #[serde(rename = "statusText")]
    pub status_text: String,
    #[serde(rename = "sizeBytes", default)]
    pub size_bytes: i64,
    #[serde(rename = "analyzedAt")]
    pub analyzed_at: String,
    #[serde(default)]
    pub error: String,
}

/// 虚拟磁盘扩展名。
pub fn is_vhd_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".vhd") || lower.ends_with(".vhdx")
}

/// 递归扫描给定根目录，收集所有虚拟磁盘（路径 + 大小，按大小降序）。
pub fn scan_vhds(roots: &[PathBuf]) -> Vec<VhdDisk> {
    let mut found = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for root in roots {
        for entry in walkdir::WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .flatten()
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if !is_vhd_file(&name) {
                continue;
            }
            let path = entry.path().to_string_lossy().into_owned();
            if !seen.insert(path.clone()) {
                continue;
            }
            let size = entry.metadata().map(|m| m.len() as i64).unwrap_or(0);
            found.push(VhdDisk {
                path,
                size_bytes: size,
            });
        }
    }
    found.sort_by(|a, b| {
        b.size_bytes
            .cmp(&a.size_bytes)
            .then_with(|| a.path.cmp(&b.path))
    });
    found
}

/// 极简人类可读尺寸（GB/MB 自适应）。
pub fn human_bytes(n: i64) -> String {
    const GB: i64 = 1024 * 1024 * 1024;
    const MB: i64 = 1024 * 1024;
    if n >= GB {
        format!("{:.1} GB", n as f64 / GB as f64)
    } else if n >= MB {
        format!("{:.1} MB", n as f64 / MB as f64)
    } else {
        format!("{n} B")
    }
}

fn file_size(path: &Path) -> i64 {
    std::fs::metadata(path).map(|m| m.len() as i64).unwrap_or(0)
}

/// WinSxS 后台分析的状态缓存（进程内共享）。
#[derive(Default)]
struct AnalyzeState {
    running: bool,
    cancelled: bool,
    last: Option<WinSxSResult>,
    token: Option<crate::scan::CancelToken>,
}

static ANALYZE: std::sync::OnceLock<Mutex<AnalyzeState>> = std::sync::OnceLock::new();

fn analyze_state() -> std::sync::MutexGuard<'static, AnalyzeState> {
    ANALYZE
        .get_or_init(|| Mutex::new(AnalyzeState::default()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// 取消正在进行的 WinSxS 分析：置位令牌后由执行循环杀掉 DISM 子进程。
pub fn cancel_winsxs_analyze() -> bool {
    let mut s = analyze_state();
    if !s.running {
        return false;
    }
    s.running = false;
    s.cancelled = true;
    if let Some(token) = s.token.take() {
        token.cancel();
    }
    true
}

/// 非阻塞触发 DISM 只读分析；已有分析在跑时返回 false。
pub fn start_winsxs_analyze(on_done: impl Fn(WinSxSResult) + Send + 'static) -> bool {
    let token = crate::scan::CancelToken::new();
    {
        let mut s = analyze_state();
        if s.running {
            return false;
        }
        s.running = true;
        s.cancelled = false;
        s.token = Some(token.clone());
    }
    std::thread::spawn(move || {
        let result = run_dism_analyze_with(&token);
        let cancelled = token.is_cancelled();
        {
            let mut s = analyze_state();
            s.running = false;
            s.token = None;
            if !cancelled {
                s.last = Some(result.clone());
            }
        }
        // 取消后不推结果，前端取消按钮自行复位进度。
        if !cancelled {
            on_done(result);
        }
    });
    true
}

/// 执行 DISM 只读分析（不修改系统状态）。
/// 取消请求会在 10ms 轮询内杀掉 DISM 子进程。
fn run_dism_analyze_with(cancel: &crate::scan::CancelToken) -> WinSxSResult {
    let Ok(text) = crate::executil::run_cancellable(
        "Dism.exe",
        &["/online", "/Cleanup-Image", "/AnalyzeComponentStore"],
        std::time::Duration::from_secs(120),
        cancel,
    ) else {
        return WinSxSResult {
            ok: false,
            status_text: if cancel.is_cancelled() {
                "分析已取消".into()
            } else {
                "无法执行 DISM 分析".into()
            },
            error: if cancel.is_cancelled() {
                String::new()
            } else {
                "Dism.exe 不可用".into()
            },
            ..WinSxSResult::default()
        };
    };
    let (status, size) = parse_analyze_output(&text);
    WinSxSResult {
        ok: true,
        status_text: status,
        size_bytes: size,
        analyzed_at: chrono::Utc::now().to_rfc3339(),
        error: String::new(),
    }
}

/// 解析 DISM 分析输出：取「实际大小」行与可回收大小。
pub fn parse_analyze_output(out: &str) -> (String, i64) {
    let mut size = 0i64;
    let mut status = String::new();
    for line in out.lines() {
        let lower = line.to_ascii_lowercase();
        if (lower.contains("actual size") || line.contains("实际大小"))
            && let Some(v) = parse_size_mb(line)
        {
            size = v;
            status = format!("组件存储实际大小 ≈ {}", human_bytes(v));
        }
    }
    if status.is_empty() {
        status = first_line(out).to_string();
    }
    (status, size)
}

fn parse_size_mb(line: &str) -> Option<i64> {
    // 形如 "Actual Size : 12.34 GB" 或 "12.34 GB"。
    let num: String = line
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    if num.is_empty() {
        // 数字可能在冒号之后。
        let after = line.split(':').nth(1)?.trim();
        let num: String = after
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        if num.is_empty() {
            return None;
        }
        let v: f64 = num.parse().ok()?;
        let lower = line.to_ascii_lowercase();
        if lower.contains("gb") {
            return Some((v * 1024.0 * 1024.0 * 1024.0) as i64);
        }
        if lower.contains("mb") {
            return Some((v * 1024.0 * 1024.0) as i64);
        }
        return None;
    }
    let v: f64 = num.parse().ok()?;
    let lower = line.to_ascii_lowercase();
    if lower.contains("gb") {
        Some((v * 1024.0 * 1024.0 * 1024.0) as i64)
    } else if lower.contains("mb") {
        Some((v * 1024.0 * 1024.0) as i64)
    } else {
        None
    }
}

fn first_line(s: &str) -> &str {
    s.lines().next().unwrap_or("").trim()
}

/// Windows 虚拟磁盘常见根目录；其它平台为空。
pub fn vhdx_roots() -> Vec<PathBuf> {
    if !cfg!(target_os = "windows") {
        return Vec::new();
    }
    let mut roots = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let local = PathBuf::from(local);
        roots.push(local.join("Packages"));
        roots.push(local.join("Docker"));
        roots.push(local.join("wsl"));
    }
    if let Some(program_data) = std::env::var_os("ProgramData") {
        roots.push(PathBuf::from(program_data).join("Microsoft/Windows/Containers"));
    }
    if let Some(user_profile) = std::env::var_os("USERPROFILE") {
        roots.push(PathBuf::from(user_profile));
    }
    roots
}

/// 返回瘦身条目清单。Windows 上有真实测量，其它平台返回空清单。
pub fn items() -> Vec<Item> {
    if !cfg!(target_os = "windows") {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(4);
    // 休眠文件。
    let enabled = hibernation_enabled();
    let hib_size = file_size(Path::new(&hiberfil_path()));
    out.push(Item {
        id: ItemId::Hibernation,
        name: "休眠文件".into(),
        description: "Windows 休眠功能会创建与内存大小相当的 hiberfil.sys 文件".into(),
        warning: "关闭休眠将导致快速启动功能失效，电脑无法进入休眠状态".into(),
        size_bytes: hib_size,
        status_text: if enabled {
            "当前已启用休眠和快速启动相关能力".into()
        } else {
            "当前已关闭休眠，hiberfil.sys 不再占用系统盘空间".into()
        },
        guide: if enabled {
            "powercfg /h off"
        } else {
            "powercfg /h on"
        }
        .into(),
        analyzing: false,
        vhds: Vec::new(),
    });
    // 页面文件（只测量 + 指引，不迁移）。
    let pagefile = format!(
        "{}\\pagefile.sys",
        std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into())
    );
    out.push(Item {
        id: ItemId::Pagefile,
        name: "页面文件".into(),
        description: "虚拟内存页面文件（pagefile.sys）".into(),
        warning: "调整虚拟内存需要在系统属性中操作，错误配置可能导致系统不稳定".into(),
        size_bytes: file_size(Path::new(&pagefile)),
        status_text: "在「系统属性 → 高级 → 性能设置 → 虚拟内存」中调整".into(),
        guide: "sysdm.cpl（打开系统属性）".into(),
        analyzing: false,
        vhds: Vec::new(),
    });
    // WinSxS（异步分析）。
    let (running, cached) = {
        let s = analyze_state();
        (s.running, s.last.clone())
    };
    let mut item = Item {
        id: ItemId::WinSxS,
        name: "WinSxS 组件存储".into(),
        description: "Windows 组件存储，随更新累积增长；可清理被取代的旧组件".into(),
        warning: "清理不可逆：被取代的旧组件删除后无法卸载对应更新".into(),
        size_bytes: 0,
        status_text: cached
            .as_ref()
            .map(|c| c.status_text.clone())
            .unwrap_or_default(),
        guide: "Dism.exe /online /Cleanup-Image /StartComponentCleanup（不带 /ResetBase）".into(),
        analyzing: running,
        vhds: Vec::new(),
    };
    if let Some(c) = &cached
        && c.ok
    {
        item.size_bytes = c.size_bytes;
    } else if !running {
        item.analyzing = true;
    }
    out.push(item);
    // WSL2 / Docker / Hyper-V 虚拟磁盘（发现 + 测量，只引导不执行）。
    let disks = scan_vhds(&vhdx_roots());
    let total: i64 = disks.iter().map(|d| d.size_bytes).sum();
    let guide = if disks.is_empty() {
        String::new()
    } else {
        "wsl --shutdown\nDism.exe /Online /Optimize-VHD:\"<vhdx 路径>\" /Mode:Full\n（对清单中每一块 vhdx 各执行一次，需管理员终端）".into()
    };
    let status_text = if guide.is_empty() {
        "未发现虚拟磁盘（未安装 WSL2 / Docker / Hyper-V）".to_string()
    } else {
        format!(
            "发现 {} 块虚拟磁盘，合计 {}；压缩前先 wsl --shutdown（需管理员终端）",
            disks.len(),
            human_bytes(total)
        )
    };
    out.push(Item {
        id: ItemId::Wsl2Vhdx,
        name: "WSL2 虚拟磁盘".into(),
        description: "WSL2 / Docker Desktop / Hyper-V 的 .vhdx 虚拟磁盘；虚拟盘只涨不缩，Linux 内删文件不释放宿主机空间".into(),
        warning: "压缩不可逆但不动文件内容；必须先 wsl --shutdown，否则磁盘被占用压缩会失败".into(),
        size_bytes: total,
        status_text,
        guide,
        analyzing: false,
        vhds: disks,
    });
    out
}

#[cfg(target_os = "windows")]
fn hiberfil_path() -> String {
    format!(
        "{}\\hiberfil.sys",
        std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into())
    )
}

#[cfg(not(target_os = "windows"))]
fn hiberfil_path() -> String {
    String::new()
}

#[cfg(target_os = "windows")]
fn hibernation_enabled() -> bool {
    // 注册表 HKLM\SYSTEM\CurrentControlSet\Control\Power HibernateEnabled。
    let out = std::process::Command::new("reg")
        .args([
            "query",
            r"HKLM\SYSTEM\CurrentControlSet\Control\Power",
            "/v",
            "HibernateEnabled",
        ])
        .output();
    match out {
        Ok(o) if o.status.success() => {
            let text = String::from_utf8_lossy(&o.stdout);
            text.split_whitespace().any(|t| t == "0x1")
        }
        _ => false,
    }
}

#[cfg(not(target_os = "windows"))]
fn hibernation_enabled() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vhd_detection_is_extension_based() {
        assert!(is_vhd_file("disk.vhdx"));
        assert!(is_vhd_file("DISK.VHD"));
        assert!(!is_vhd_file("disk.iso"));
    }

    #[test]
    fn human_bytes_scales() {
        assert_eq!(human_bytes(512), "512 B");
        assert_eq!(human_bytes(2 * 1024 * 1024), "2.0 MB");
        assert_eq!(human_bytes(3 * 1024 * 1024 * 1024), "3.0 GB");
    }

    #[test]
    fn scan_vhds_finds_and_sorts() {
        let root = std::env::temp_dir().join(format!(
            "cachepal-slim-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.vhdx"), vec![0u8; 4096]).unwrap();
        std::fs::write(root.join("b.vhd"), vec![0u8; 1024]).unwrap();
        std::fs::write(root.join("c.txt"), b"x").unwrap();
        let found = scan_vhds(std::slice::from_ref(&root));
        assert_eq!(found.len(), 2);
        assert!(found[0].path.ends_with("a.vhdx"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn parse_analyze_output_extracts_size() {
        let out =
            "Windows Explorer Reported Size of Component Store : 5.00 GB\nActual Size : 3.50 GB\n";
        let (status, size) = parse_analyze_output(out);
        assert_eq!(size, (3.5 * 1024.0 * 1024.0 * 1024.0) as i64);
        assert!(status.contains("3.5 GB"));
    }

    #[test]
    fn items_are_empty_off_windows() {
        if cfg!(target_os = "windows") {
            assert_eq!(items().len(), 4);
        } else {
            assert!(items().is_empty());
        }
    }
}

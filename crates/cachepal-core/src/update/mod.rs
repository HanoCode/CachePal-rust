//! 应用自更新：feed 拉取、版本比较、下载校验、Stage/Install/Relaunch/RemoveOld。
//!
//! 安全约束：更新源与资产地址必须是 HTTPS（本机回环地址的 http 仅供本地
//! 端到端测试）；资产必须带 sha256，缺失一律拒绝安装；macOS 上先校验
//! codesign 签名再替换。

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// 更新源地址（服务器 /api/latest 接口）。
pub const DEFAULT_FEED: &str = "https://cachepal.ecod.cc/api/latest";

pub const ERR_NOT_WRITABLE: &str = "没有权限替换程序所在的文件夹，请到下载页手动下载新版本";
pub const ERR_NOT_BUNDLE: &str = "当前不是从 .app 启动，无法自动更新，请到下载页手动下载";
pub const ERR_NOT_SUPPORTED: &str = "当前平台暂不支持自动更新";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub assets: HashMap<String, Asset>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Asset {
    pub url: String,
    #[serde(default)]
    pub size: i64,
    #[serde(default)]
    pub sha256: String,
}

use std::collections::HashMap;

/// 更新源地址；开发构建允许用 CACHEPAL_UPDATE_FEED 覆盖。
pub fn feed() -> String {
    std::env::var("CACHEPAL_UPDATE_FEED")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_FEED.to_string())
}

fn is_loopback_host(host: &str) -> bool {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if host == "localhost" || host == "::1" {
        return true;
    }
    match host.parse::<std::net::IpAddr>() {
        Ok(ip) => ip.is_loopback(),
        Err(_) => false,
    }
}

/// 要求更新源/资产地址为带主机的 HTTPS URL；唯一例外是本机回环的 http。
pub fn validate_https_url(raw: &str) -> Result<(), String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("更新源必须带有主机".into());
    }
    let (scheme, rest) = raw
        .split_once("://")
        .ok_or_else(|| "更新源必须使用 HTTPS".to_string())?;
    let scheme = scheme.to_ascii_lowercase();
    let authority = rest.split('/').next().unwrap_or("");
    if authority.contains('@') {
        return Err("更新源地址不得内嵌用户名或密码".into());
    }
    let host = authority.split(':').next().unwrap_or(authority);
    if host.is_empty() {
        return Err("更新源必须带有主机".into());
    }
    if scheme == "https" {
        return Ok(());
    }
    if scheme == "http" && is_loopback_host(host) {
        return Ok(());
    }
    Err("更新源必须使用 HTTPS".into())
}

/// 解析语义化版本（只比较三段数字，忽略前缀）。
fn parse(v: &str) -> (u64, u64, u64) {
    let cleaned = v.trim().trim_start_matches('v');
    let core = cleaned
        .split(['-', '+'])
        .next()
        .unwrap_or(cleaned);
    let mut parts = core.split('.');
    let a = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let b = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let c = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    (a, b, c)
}

/// a 是否比 b 新。
pub fn newer(a: &str, b: &str) -> bool {
    parse(a) > parse(b)
}

/// 版本是否是已发布版本（不含 dev / 预发布标记）。
pub fn released(v: &str) -> bool {
    let v = v.trim();
    if v.is_empty() || v == "dev" {
        return false;
    }
    !v.contains('-') && !v.contains("alpha") && !v.contains("beta")
}

/// 当前平台的安装包名。
pub fn asset_name() -> String {
    asset_name_for(std::env::consts::OS, std::env::consts::ARCH)
}

pub fn asset_name_for(goos: &str, goarch: &str) -> String {
    match goos {
        "windows" => {
            if goarch == "amd64" {
                "CachePal-windows-x64.zip".into()
            } else {
                "CachePal-windows-arm64.zip".into()
            }
        }
        "macos" | "darwin" => {
            if goarch == "aarch64" {
                "CachePal-macos-arm64.zip".into()
            } else {
                "CachePal-macos-x64.zip".into()
            }
        }
        _ => String::new(),
    }
}

/// 当前程序路径（解析符号链接）。
pub fn self_path() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(std::fs::canonicalize(&exe).unwrap_or(exe))
}

/// exe 所在的 .app 路径；不在 .app 内时返回空串。
pub fn bundle_of(exe: &str) -> String {
    const MARKER: &str = ".app/Contents/MacOS/";
    match exe.find(MARKER) {
        Some(i) => exe[..i + ".app".len()].to_string(),
        None => String::new(),
    }
}

/// 报告 dir 是否可写：实际创建并删除一个临时文件来检查。
pub fn writable(dir: &Path) -> bool {
    let probe = dir.join(".cachepal-write-test");
    match std::fs::write(&probe, b"x") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// 当前程序能否自动替换自己。
pub fn can_replace() -> bool {
    let Ok(exe) = self_path() else {
        return false;
    };
    if cfg!(target_os = "windows") {
        return writable(exe.parent().unwrap_or(Path::new(".")));
    }
    if cfg!(target_os = "macos") {
        let b = bundle_of(&exe.to_string_lossy());
        if b.is_empty() {
            return false;
        }
        let p = PathBuf::from(b);
        return writable(p.parent().unwrap_or(Path::new(".")));
    }
    false
}

/// 拉取更新源的最新版本信息。
pub fn latest(feed_url: &str) -> Result<Release, String> {
    validate_https_url(feed_url)?;
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(feed_url)
        .header("Accept", "application/json")
        .send()
        .map_err(|e| e.to_string())?;
    if resp.status() != reqwest::StatusCode::OK {
        return Err(format!("更新源返回 {}", resp.status()));
    }
    let rel: Release = resp.json().map_err(|e| e.to_string())?;
    Ok(rel)
}

/// 下载资产到 path 并校验 SHA-256；网络中断时最多重试两次。
pub fn download(
    asset: &Asset,
    path: &Path,
    mut progress: impl FnMut(i64, i64),
) -> Result<(), String> {
    if asset.url.is_empty() {
        return Err("更新源缺少下载地址".into());
    }
    if asset.sha256.is_empty() {
        return Err("更新源未提供校验值，已拒绝安装".into());
    }
    validate_https_url(&asset.url)?;
    let mut last_err = String::new();
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_secs(attempt as u64 * 2));
        }
        match fetch_asset(asset, path, &mut progress) {
            Ok(()) => return Ok(()),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

fn fetch_asset(
    asset: &Asset,
    path: &Path,
    progress: &mut impl FnMut(i64, i64),
) -> Result<(), String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(|e| e.to_string())?;
    let mut resp = client
        .get(&asset.url)
        .send()
        .map_err(|e| e.to_string())?;
    use std::io::Read as _;
    if resp.status() != reqwest::StatusCode::OK {
        return Err(format!("下载失败：{}", resp.status()));
    }
    let total = asset.size.max(0);
    let mut done = 0i64;
    let mut file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    use std::io::Write as _;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = resp.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        done += n as i64;
        progress(done, total);
    }
    file.flush().map_err(|e| e.to_string())?;
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let got = format!("{:x}", Sha256::digest(&data));
    if got != asset.sha256.trim().to_ascii_lowercase() {
        let _ = std::fs::remove_file(path);
        return Err("下载内容校验失败（sha256 不一致）".into());
    }
    Ok(())
}

/// 校验 macOS .app 的 codesign 签名。
pub fn verify_bundle_signature(app: &Path) -> Result<(), String> {
    if !cfg!(target_os = "macos") {
        return Err(ERR_NOT_SUPPORTED.into());
    }
    let out = std::process::Command::new("/usr/bin/codesign")
        .arg("--verify")
        .arg("--deep")
        .arg("--strict")
        .arg(app)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if msg.is_empty() {
            "新版本签名校验失败".into()
        } else {
            msg
        });
    }
    Ok(())
}

/// 把新版本下载到可替换的位置，返回待安装路径。
/// Windows 返回与当前 exe 同目录的 .new 文件；macOS 返回解压后的 CachePal.app。
pub fn stage(
    rel: &Release,
    progress: impl FnMut(i64, i64),
) -> Result<PathBuf, String> {
    let name = asset_name();
    if name.is_empty() {
        return Err(ERR_NOT_SUPPORTED.into());
    }
    let Some(asset) = rel.assets.get(&name) else {
        return Err(format!(
            "版本 {} 没有适用于本机的安装包（{name}）",
            rel.version
        ));
    };
    let self_exe = self_path()?;
    if cfg!(target_os = "windows") {
        let dir = self_exe.parent().unwrap_or(Path::new("."));
        if !writable(dir) {
            return Err(ERR_NOT_WRITABLE.into());
        }
        let mut staged = self_exe.as_os_str().to_os_string();
        staged.push(".new");
        let staged = PathBuf::from(staged);
        download(asset, &staged, progress)?;
        return Ok(staged);
    }
    if cfg!(target_os = "macos") {
        let bundle = bundle_of(&self_exe.to_string_lossy());
        if bundle.is_empty() {
            return Err(ERR_NOT_BUNDLE.into());
        }
        let bundle_path = PathBuf::from(&bundle);
        let parent = bundle_path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("/"));
        if !writable(&parent) {
            return Err(ERR_NOT_WRITABLE.into());
        }
        let dir = tempdir_in(&parent, ".cachepal-update-")?;
        let zip = dir.join(&name);
        if let Err(e) = download(asset, &zip, progress) {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(e);
        }
        let out = dir.join("app");
        let unzipped = std::process::Command::new("/usr/bin/ditto")
            .args(["-x", "-k"])
            .arg(&zip)
            .arg(&out)
            .output()
            .map_err(|e| e.to_string())?;
        if !unzipped.status.success() {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(format!(
                "解压失败：{}",
                String::from_utf8_lossy(&unzipped.stderr).trim()
            ));
        }
        let app = out.join("CachePal.app");
        if let Err(e) = verify_bundle_signature(&app) {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(e);
        }
        return Ok(app);
    }
    Err(ERR_NOT_SUPPORTED.into())
}

fn tempdir_in(parent: &Path, prefix: &str) -> Result<PathBuf, String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = parent.join(format!("{prefix}{stamp}"));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// 用暂存的新版本替换当前程序。Windows 允许改名正在运行的 exe：
/// 先把当前 exe 挪到 .old，再把新文件放到原位，失败则放回。
pub fn install(staged: &Path) -> Result<(), String> {
    let self_exe = self_path()?;
    if cfg!(target_os = "windows") {
        return install_windows(&self_exe, staged);
    }
    if cfg!(target_os = "macos") {
        let bundle = bundle_of(&self_exe.to_string_lossy());
        if bundle.is_empty() {
            return Err(ERR_NOT_BUNDLE.into());
        }
        let bundle_path = PathBuf::from(&bundle);
        let mut old = bundle_path.as_os_str().to_os_string();
        old.push(".old");
        let old = PathBuf::from(old);
        let _ = std::fs::remove_dir_all(&old);
        std::fs::rename(&bundle_path, &old).map_err(|e| format!("无法挪开当前程序：{e}"))?;
        if let Err(e) = std::fs::rename(staged, &bundle_path) {
            let _ = std::fs::rename(&old, &bundle_path); // 放回原来的程序
            return Err(format!("无法放入新版本：{e}"));
        }
        if let Some(parent) = staged.parent() {
            let _ = std::fs::remove_dir_all(parent);
        }
        return Ok(());
    }
    Err(ERR_NOT_SUPPORTED.into())
}

/// Windows 替换链路的纯文件操作，便于在非 Windows 环境单测。
pub fn install_windows(self_exe: &Path, staged: &Path) -> Result<(), String> {
    let mut old = self_exe.as_os_str().to_os_string();
    old.push(".old");
    let old = PathBuf::from(old);
    let _ = std::fs::remove_file(&old);
    if let Err(e) = move_with_retry(self_exe, &old) {
        let _ = std::fs::remove_file(staged);
        return Err(format!(
            "无法挪开当前程序（可能被杀毒软件或同步盘占用），请稍后重试：{e}"
        ));
    }
    if let Err(e) = std::fs::rename(staged, self_exe) {
        let _ = std::fs::rename(&old, self_exe); // 放回原来的程序
        return Err(format!("无法放入新版本：{e}"));
    }
    Ok(())
}

fn move_with_retry(from: &Path, to: &Path) -> Result<(), String> {
    let mut err = String::new();
    for i in 0..6 {
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => {
                err = e.to_string();
                std::thread::sleep(std::time::Duration::from_millis((i + 1) * 300));
            }
        }
    }
    Err(err)
}

/// 启动 self 指向的新版本（调用方随后退出当前进程）。
pub fn relaunch(self_exe: &str) -> Result<(), String> {
    let bundle = bundle_of(self_exe);
    let target = if bundle.is_empty() {
        self_exe.to_string()
    } else {
        bundle
    };
    if cfg!(target_os = "macos") {
        std::process::Command::new("/usr/bin/open")
            .arg(&target)
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    std::process::Command::new(&target)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// 删除上一次更新留下的旧版本文件（启动时调用）。
pub fn remove_old() {
    let Ok(self_exe) = self_path() else {
        return;
    };
    if cfg!(target_os = "macos") {
        let b = bundle_of(&self_exe.to_string_lossy());
        if !b.is_empty() {
            let mut old = b.clone();
            old.push_str(".old");
            let _ = std::fs::remove_dir_all(PathBuf::from(old));
        }
        return;
    }
    let mut old = self_exe.as_os_str().to_os_string();
    old.push(".old");
    let _ = std::fs::remove_file(PathBuf::from(old));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_comparison() {
        assert!(newer("1.2.0", "1.1.9"));
        assert!(!newer("1.1.9", "1.2.0"));
        assert!(newer("v2.0.0", "1.99.99"));
        assert!(!newer("1.0.0", "1.0.0"));
        assert!(released("1.0.0"));
        assert!(!released("dev"));
        assert!(!released("1.0.0-beta"));
    }

    #[test]
    fn https_url_validation() {
        assert!(validate_https_url(DEFAULT_FEED).is_ok());
        assert!(validate_https_url("http://127.0.0.1:8080/latest").is_ok());
        assert!(validate_https_url("http://example.com/latest").is_err());
        assert!(validate_https_url("https://user:pw@example.com/x").is_err());
        assert!(validate_https_url("").is_err());
    }

    #[test]
    fn asset_names_are_platform_specific() {
        assert_eq!(
            asset_name_for("windows", "amd64"),
            "CachePal-windows-x64.zip"
        );
        assert_eq!(asset_name_for("linux", "amd64"), "");
    }

    #[test]
    fn bundle_detection() {
        assert_eq!(
            bundle_of("/Applications/CachePal.app/Contents/MacOS/CachePal"),
            "/Applications/CachePal.app"
        );
        assert_eq!(bundle_of("/usr/local/bin/cachepal"), "");
    }

    #[test]
    fn download_requires_checksum_and_https() {
        let asset = Asset {
            url: "https://example.com/a.zip".into(),
            size: 1,
            sha256: String::new(),
        };
        assert!(download(&asset, Path::new("/tmp/x.zip"), |_, _| {}).is_err());
        let http = Asset {
            url: "http://example.com/a.zip".into(),
            size: 1,
            sha256: "aa".into(),
        };
        assert!(download(&http, Path::new("/tmp/x.zip"), |_, _| {}).is_err());
    }

    #[test]
    fn windows_install_replaces_and_rolls_back() {
        let dir = std::env::temp_dir().join(format!(
            "cachepal-update-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let self_exe = dir.join("cachepal.exe");
        let staged = dir.join("cachepal.exe.new");
        std::fs::write(&self_exe, b"old").unwrap();
        std::fs::write(&staged, b"new").unwrap();
        install_windows(&self_exe, &staged).unwrap();
        assert_eq!(std::fs::read(&self_exe).unwrap(), b"new");
        assert!(!staged.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}

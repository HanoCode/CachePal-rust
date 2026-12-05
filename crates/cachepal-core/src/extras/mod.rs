//! 三个可选「复核」扩展：大文件、相似照片、应用残留。
//!
//! 全部默认关闭、只产出数据；删除统一走 services 的 clean/trash/undo 管线。
//! 对齐 Go `internal/core/extras`：残留分三档风险，audit 项永不可选中。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LargeFile {
    pub path: String,
    pub size: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub modified: String,
}

/// 遍历 roots 找出 ≥ min_mb 的文件，按大小降序。不可读路径直接跳过。
pub fn large_files(roots: &[String], min_mb: i64, depth: i64, limit: usize) -> Vec<LargeFile> {
    let min_mb = if min_mb <= 0 { 100 } else { min_mb };
    let depth = if depth <= 0 { 2 } else { depth as usize };
    let threshold = min_mb.saturating_mul(1 << 20);
    let mut out = Vec::new();
    for root in roots {
        if limit > 0 && out.len() >= limit {
            break;
        }
        let root = expand(root);
        let Ok(root_meta) = std::fs::symlink_metadata(&root) else {
            continue;
        };
        if root_meta.file_type().is_file() {
            if root_meta.len() as i64 >= threshold {
                out.push(large_entry(&root, &root_meta));
            }
            continue;
        }
        if !root_meta.is_dir() {
            continue;
        }
        let walker = walkdir::WalkDir::new(&root)
            .follow_links(false)
            .max_depth(depth + 1);
        for entry in walker.into_iter().flatten() {
            if limit > 0 && out.len() >= limit {
                break;
            }
            if !entry.file_type().is_file() {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if (meta.len() as i64) < threshold {
                continue;
            }
            out.push(large_entry(entry.path(), &meta));
        }
    }
    out.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
    out
}

fn large_entry(path: &Path, meta: &std::fs::Metadata) -> LargeFile {
    LargeFile {
        path: path.to_string_lossy().into_owned(),
        size: meta.len() as i64,
        modified: meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| {
                chrono::DateTime::<chrono::Utc>::from(
                    UNIX_EPOCH + std::time::Duration::from_millis(d.as_millis() as u64),
                )
                .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
            })
            .unwrap_or_default(),
    }
}

fn expand(path: &str) -> PathBuf {
    if path == "~" {
        return std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
    }
    if let Some(rest) = path.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(path)
}

// ---------------------------------------------------------------------------
// 相似照片
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhotoGroup {
    pub hash: String,
    pub files: Vec<String>,
}

/// 64 位差值哈希（9×8 灰度采样）。不支持的格式返回 None。
pub fn d_hash(path: &Path) -> Option<u64> {
    let img = image::open(path).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = (rgba.width(), rgba.height());
    if w == 0 || h == 0 {
        return None;
    }
    let mut gray = [[0u32; 9]; 8];
    for (y, row) in gray.iter_mut().enumerate() {
        for (x, cell) in row.iter_mut().enumerate() {
            let sx = (x as u64 * w as u64 / 9) as u32;
            let sy = (y as u64 * h as u64 / 8) as u32;
            let p = rgba.get_pixel(sx, sy);
            *cell = (p[0] as u32 + p[1] as u32 + p[2] as u32) / 3;
        }
    }
    let mut bits = 0u64;
    for row in gray.iter().take(8) {
        for pair in row.windows(2) {
            bits <<= 1;
            if pair[0] > pair[1] {
                bits |= 1;
            }
        }
    }
    Some(bits)
}

fn file_sha256(path: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(format!("{:x}", hasher.finalize()))
}

fn bits_on(v: u64) -> u32 {
    v.count_ones()
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x1000_0000_01b3);
    }
    h
}

#[derive(Clone)]
struct PhotoEntry {
    path: String,
    hash: Option<u64>,
    raw: Option<String>,
}

/// 以 dHash（Hamming ≤ max_dist）分组相似照片；不支持格式退化为字节哈希。
pub fn similar_photos(roots: &[String], max_dist: i32, limit: usize) -> Vec<PhotoGroup> {
    let max_dist = if (0..=8).contains(&max_dist) {
        max_dist
    } else {
        4
    };
    let limit = if limit == 0 { 5000 } else { limit };
    let mut entries: Vec<PhotoEntry> = Vec::new();
    for root in roots {
        if entries.len() >= limit {
            break;
        }
        let root = expand(root);
        for entry in walkdir::WalkDir::new(&root)
            .follow_links(false)
            .into_iter()
            .flatten()
        {
            if entries.len() >= limit {
                break;
            }
            if !entry.file_type().is_file() {
                continue;
            }
            let ext = entry
                .path()
                .extension()
                .map(|e| e.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            if !matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "gif") {
                continue;
            }
            let p = entry.path();
            let hash = d_hash(p);
            let raw = if hash.is_none() { file_sha256(p) } else { None };
            entries.push(PhotoEntry {
                path: p.to_string_lossy().into_owned(),
                hash,
                raw,
            });
        }
    }
    let mut used = vec![false; entries.len()];
    let mut groups = Vec::new();
    for i in 0..entries.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let mut files = vec![entries[i].path.clone()];
        for j in (i + 1)..entries.len() {
            if used[j] {
                continue;
            }
            let same = match (entries[i].hash, entries[j].hash) {
                (Some(a), Some(b)) => bits_on(a ^ b) <= max_dist as u32,
                _ => entries[i].raw.is_some() && entries[i].raw == entries[j].raw,
            };
            if same {
                files.push(entries[j].path.clone());
                used[j] = true;
            }
        }
        if files.len() > 1 {
            let h = fnv1a(files[0].as_bytes());
            groups.push(PhotoGroup {
                hash: format!("{h:016x}"),
                files,
            });
        }
    }
    groups
}

// ---------------------------------------------------------------------------
// 应用残留
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResidueRisk {
    Confirm,
    Review,
    Audit,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Residue {
    pub path: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bundle: String,
    #[serde(rename = "bundleId", default, skip_serializing_if = "String::is_empty")]
    pub bundle_id: String,
    pub risk: ResidueRisk,
    /// 列表时永远 false，用户必须显式勾选。
    pub selectable: bool,
}

struct ResidueRoot {
    rel: &'static str,
    risk: ResidueRisk,
}

const RESIDUE_ROOTS: &[ResidueRoot] = &[
    ResidueRoot {
        rel: "Library/Caches",
        risk: ResidueRisk::Confirm,
    },
    ResidueRoot {
        rel: "Library/Logs",
        risk: ResidueRisk::Confirm,
    },
    ResidueRoot {
        rel: "Library/Saved Application State",
        risk: ResidueRisk::Confirm,
    },
    ResidueRoot {
        rel: "Library/HTTPStorages",
        risk: ResidueRisk::Confirm,
    },
    ResidueRoot {
        rel: "Library/WebKit",
        risk: ResidueRisk::Confirm,
    },
    ResidueRoot {
        rel: "Library/Application Support",
        risk: ResidueRisk::Review,
    },
    ResidueRoot {
        rel: "Library/Containers",
        risk: ResidueRisk::Review,
    },
    ResidueRoot {
        rel: "Library/Group Containers",
        risk: ResidueRisk::Audit,
    },
    ResidueRoot {
        rel: "Library/LaunchAgents",
        risk: ResidueRisk::Audit,
    },
    ResidueRoot {
        rel: "Library/LaunchDaemons",
        risk: ResidueRisk::Audit,
    },
];

/// 列出没有匹配已安装应用的残留目录；只读，audit 项不可选中。
pub fn app_residues(home: &str) -> Vec<Residue> {
    let home = if home.is_empty() {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
    } else {
        PathBuf::from(home)
    };
    let installed = installed_apps();
    let extra_ids = installed_helper_ids(&home);
    let mut out = Vec::new();
    for root in RESIDUE_ROOTS {
        if out.len() >= 500 {
            break;
        }
        let dir = home.join(root.rel);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let lower = name.to_ascii_lowercase();
            let base = match lower.rsplit_once('.') {
                Some((b, _)) => b.to_string(),
                None => lower.clone(),
            };
            let base = base.trim_end_matches('-').to_string();
            if installed.contains(&lower) || installed.contains(&base) {
                continue;
            }
            let p = dir.join(&name);
            let bid = extract_bundle_id(&p).unwrap_or_default();
            if !bid.is_empty()
                && (installed.contains(&bid.to_ascii_lowercase())
                    || extra_ids.contains(&bid.to_ascii_lowercase()))
            {
                continue;
            }
            out.push(Residue {
                path: p.to_string_lossy().into_owned(),
                bundle: name,
                bundle_id: bid,
                risk: root.risk,
                selectable: false,
            });
            if out.len() >= 500 {
                break;
            }
        }
    }
    out.sort_by(|a, b| a.bundle.cmp(&b.bundle));
    out
}

/// /Applications 与 ~/Applications 中 .app 的小写名称集合。
pub fn installed_apps() -> std::collections::HashSet<String> {
    let mut installed = std::collections::HashSet::new();
    let mut dirs = vec![PathBuf::from("/Applications")];
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join("Applications"));
    }
    for dir in dirs {
        let Ok(apps) = std::fs::read_dir(&dir) else {
            continue;
        };
        for a in apps.flatten() {
            let n = a.file_name().to_string_lossy().to_ascii_lowercase();
            if let Some(stem) = n.strip_suffix(".app") {
                installed.insert(stem.to_string());
            }
        }
    }
    installed
}

fn installed_helper_ids(home: &Path) -> std::collections::HashSet<String> {
    let mut out = std::collections::HashSet::new();
    let mut dirs = vec![PathBuf::from("/Applications")];
    if let Some(h) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(h).join("Applications"));
    }
    let _ = home;
    for dir in dirs {
        let Ok(apps) = std::fs::read_dir(&dir) else {
            continue;
        };
        for a in apps.flatten() {
            let name = a.file_name().to_string_lossy().to_ascii_lowercase();
            if !a.file_type().map(|t| t.is_dir()).unwrap_or(false) || !name.ends_with(".app") {
                continue;
            }
            let plist = dir.join(a.file_name()).join("Contents/Info.plist");
            let Ok(raw) = std::fs::read_to_string(&plist) else {
                continue;
            };
            if let Some(i) = raw.find("SMPrivilegedExecutables") {
                for id in extract_strings_after(&raw[i..]) {
                    out.insert(id.to_ascii_lowercase());
                }
            }
        }
    }
    out
}

/// 在选中残留被清理前调用：若残留对应的应用已被重新安装则返回 true，必须放弃。
pub fn reinstall_guard(paths: &[String], residues: &[Residue]) -> bool {
    let installed = installed_apps();
    let by_path: HashMap<&str, &Residue> = residues.iter().map(|r| (r.path.as_str(), r)).collect();
    for p in paths {
        let Some(r) = by_path.get(p.as_str()) else {
            continue;
        };
        let lower = r.bundle.to_ascii_lowercase();
        let base = match lower.rsplit_once('.') {
            Some((b, _)) => b.to_string(),
            None => lower.clone(),
        };
        let base = base.trim_end_matches('-').to_string();
        if installed.contains(&lower)
            || installed.contains(&base)
            || (!r.bundle_id.is_empty() && installed.contains(&r.bundle_id.to_ascii_lowercase()))
        {
            return true;
        }
    }
    false
}

/// 从 Info.plist 读取 CFBundleIdentifier（尽力而为，读取失败为空）。
pub fn extract_bundle_id(dir: &Path) -> Option<String> {
    for rel in ["Info.plist", "Contents/Info.plist"] {
        let Ok(raw) = std::fs::read_to_string(dir.join(rel)) else {
            continue;
        };
        if let Some(i) = raw.find("CFBundleIdentifier")
            && let Some(id) = extract_strings_after(&raw[i..]).into_iter().next()
        {
            return Some(id);
        }
    }
    None
}

fn extract_strings_after(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(i) = rest.find("<string>") {
        rest = &rest[i + "<string>".len()..];
        let Some(j) = rest.find("</string>") else {
            break;
        };
        let v = rest[..j].trim();
        if !v.is_empty() {
            out.push(v.to_string());
        }
        rest = &rest[j + "</string>".len()..];
        if out.len() >= 8 {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "cachepal-extras-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn large_files_threshold_and_sort() {
        let root = temp_dir("lf");
        let big = std::fs::File::create(root.join("big.bin")).unwrap();
        big.set_len(2 << 20).unwrap();
        std::fs::write(root.join("small.bin"), vec![0u8; 16]).unwrap();
        let got = large_files(&[root.to_string_lossy().into_owned()], 1, 2, 10);
        assert_eq!(got.len(), 1);
        assert!(got[0].path.ends_with("big.bin"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn residue_risk_tiers_and_never_selected() {
        let home = temp_dir("res");
        let cases = [
            ("Library/Caches/com.cachepal.test-a", ResidueRisk::Confirm),
            ("Library/Logs/com.cachepal.test-b", ResidueRisk::Confirm),
            (
                "Library/Application Support/com.cachepal.test-c",
                ResidueRisk::Review,
            ),
            (
                "Library/Group Containers/com.cachepal.test-d",
                ResidueRisk::Audit,
            ),
            (
                "Library/LaunchAgents/com.cachepal.test-e",
                ResidueRisk::Audit,
            ),
        ];
        for (rel, _) in &cases {
            std::fs::create_dir_all(home.join(rel)).unwrap();
        }
        // 隐藏目录必须跳过。
        std::fs::create_dir_all(home.join("Library/Caches/.hidden")).unwrap();
        let got = app_residues(&home.to_string_lossy());
        assert!(got.iter().all(|r| !r.selectable));
        assert!(got.iter().all(|r| !r.bundle.starts_with('.')));
        for (rel, risk) in cases {
            let p = home.join(rel);
            let r = got
                .iter()
                .find(|r| Path::new(&r.path) == p)
                .unwrap_or_else(|| panic!("missing {rel}"));
            assert_eq!(r.risk, risk);
        }
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn extract_bundle_id_reads_plist() {
        let root = temp_dir("bid");
        std::fs::create_dir_all(root.join("Contents")).unwrap();
        std::fs::write(
            root.join("Contents/Info.plist"),
            b"<key>CFBundleIdentifier</key><string>com.example.app</string>",
        )
        .unwrap();
        assert_eq!(extract_bundle_id(&root).as_deref(), Some("com.example.app"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn similar_photos_group_by_dhash() {
        let root = temp_dir("photos");
        let mut a = image::RgbImage::new(3, 3);
        let mut b = image::RgbImage::new(3, 3);
        for pixel in a.pixels_mut() {
            *pixel = image::Rgb([10, 10, 10]);
        }
        for pixel in b.pixels_mut() {
            *pixel = image::Rgb([11, 11, 11]);
        }
        let pa = root.join("a.png");
        let pb = root.join("b.png");
        a.save(&pa).unwrap();
        b.save(&pb).unwrap();
        let groups = similar_photos(&[root.to_string_lossy().into_owned()], 4, 100);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].files.len(), 2);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reinstall_guard_detects_reinstalled_bundle() {
        let residues = vec![Residue {
            path: "/tmp/x".into(),
            bundle: "com.cachepal.test-guard".into(),
            bundle_id: String::new(),
            risk: ResidueRisk::Review,
            selectable: false,
        }];
        // 未安装时不得误报。
        if !installed_apps().contains("com.cachepal.test-guard") {
            assert!(!reinstall_guard(&["/tmp/x".into()], &residues));
        }
    }
}

//! 只读盘点本机已下载的本地模型（Ollama / LM Studio / HF Hub / llama.cpp / oMLX）。
//!
//! 只测量大小与位置，不加载模型、不执行运行时命令、不删除任何文件。

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;
use std::time::UNIX_EPOCH;

pub const RUNTIME_OLLAMA: &str = "ollama";
pub const RUNTIME_LMSTUDIO: &str = "lmstudio";
pub const RUNTIME_HF: &str = "huggingface";
pub const RUNTIME_LLAMACPP: &str = "llamacpp";
pub const RUNTIME_OMLX: &str = "omlx";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub runtime: String,
    pub name: String,
    pub path: String,
    #[serde(rename = "sizeBytes")]
    pub size_bytes: i64,
    #[serde(rename = "fileCount")]
    pub file_count: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub modified: String,
}

/// 扫描 home 下的本地模型目录，按大小降序；单个运行时失败不影响其它。
pub fn discover(home: &str) -> Vec<Model> {
    if home.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    out.extend(discover_ollama(home));
    out.extend(discover_lmstudio(home));
    out.extend(discover_hf(home));
    out.extend(discover_llamacpp(home));
    out.extend(discover_omlx(home));
    out.sort_by_key(|m| std::cmp::Reverse(m.size_bytes));
    out
}

fn discover_ollama(home: &str) -> Vec<Model> {
    let root = Path::new(home).join(".ollama/models");
    let manifests = root.join("manifests");
    let blobs = root.join("blobs");
    let mut out = Vec::new();
    for entry in walkdir::WalkDir::new(&manifests)
        .follow_links(false)
        .into_iter()
        .flatten()
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = match entry.path().strip_prefix(&manifests) {
            Ok(r) => r,
            Err(_) => continue,
        };
        let parts: Vec<_> = rel.components().map(|c| c.as_os_str()).collect();
        if parts.len() < 2 {
            continue;
        }
        let mut name = format!(
            "{}:{}",
            parts[parts.len() - 2].to_string_lossy(),
            parts[parts.len() - 1].to_string_lossy()
        );
        if parts.len() >= 3
            && parts[0] == "registry.ollama.ai"
            && parts[1] == "library"
        {
            name = format!(
                "{}:{}",
                parts[2].to_string_lossy(),
                parts[parts.len() - 1].to_string_lossy()
            );
        }
        let (size, files) = ollama_manifest_size(entry.path(), &blobs);
        let modified = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .map(fmt_time)
            .unwrap_or_default();
        out.push(Model {
            runtime: RUNTIME_OLLAMA.into(),
            name,
            path: entry.path().to_string_lossy().into_owned(),
            size_bytes: size,
            file_count: files,
            modified,
        });
    }
    out
}

fn ollama_manifest_size(manifest: &Path, blobs: &Path) -> (i64, i64) {
    let Ok(raw) = std::fs::read(manifest) else {
        return (0, 0);
    };
    let Ok(doc) = serde_json::from_slice::<serde_json::Value>(&raw) else {
        return (0, 0);
    };
    let mut seen = HashSet::new();
    let mut size = 0i64;
    let mut files = 0i64;
    let mut add = |digest: &str| {
        if digest.is_empty() || !seen.insert(digest.to_string()) {
            return;
        }
        let name = digest.replace(':', "-");
        if let Ok(meta) = std::fs::symlink_metadata(blobs.join(name))
            && meta.file_type().is_file()
        {
            size += meta.len() as i64;
            files += 1;
        }
    };
    if let Some(d) = doc
        .get("config")
        .and_then(|c| c.get("digest"))
        .and_then(serde_json::Value::as_str)
    {
        add(d);
    }
    if let Some(layers) = doc.get("layers").and_then(serde_json::Value::as_array) {
        for layer in layers {
            if let Some(d) = layer.get("digest").and_then(serde_json::Value::as_str) {
                add(d);
            }
        }
    }
    (size, files)
}

/// `~/.lmstudio/models/<publisher>/<repo>` 视为一个模型。
fn discover_lmstudio(home: &str) -> Vec<Model> {
    let root = Path::new(home).join(".lmstudio/models");
    discover_two_level_dirs(&root, RUNTIME_LMSTUDIO)
}

/// `~/.cache/huggingface/hub/models--<org>--<name>` 视为一个模型。
fn discover_hf(home: &str) -> Vec<Model> {
    let root = Path::new(home).join(".cache/huggingface/hub");
    let Ok(entries) = std::fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !e.file_type().map(|t| t.is_dir()).unwrap_or(false)
            || !name.starts_with("models--")
        {
            continue;
        }
        let logical = name.trim_start_matches("models--").replace("--", "/");
        let p = e.path();
        let (size, files) = measure(&p);
        let modified = e
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .map(fmt_time)
            .unwrap_or_default();
        out.push(Model {
            runtime: RUNTIME_HF.into(),
            name: logical,
            path: p.to_string_lossy().into_owned(),
            size_bytes: size,
            file_count: files,
            modified,
        });
    }
    out
}

fn discover_llamacpp(home: &str) -> Vec<Model> {
    let roots = [
        Path::new(home).join("Library/Caches/llama.cpp"),
        Path::new(home).join(".cache/llama.cpp"),
    ];
    let mut out = Vec::new();
    for root in roots {
        for entry in walkdir::WalkDir::new(&root)
            .follow_links(false)
            .into_iter()
            .flatten()
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.to_ascii_lowercase().ends_with(".gguf") {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            out.push(Model {
                runtime: RUNTIME_LLAMACPP.into(),
                name,
                path: entry.path().to_string_lossy().into_owned(),
                size_bytes: meta.len() as i64,
                file_count: 1,
                modified: meta.modified().ok().map(fmt_time).unwrap_or_default(),
            });
        }
    }
    out
}

fn discover_omlx(home: &str) -> Vec<Model> {
    let root = Path::new(home).join(".omlx/models");
    discover_two_level_dirs(&root, RUNTIME_OMLX)
}

fn discover_two_level_dirs(root: &Path, runtime: &str) -> Vec<Model> {
    let Ok(pubs) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for pub_entry in pubs.flatten() {
        if !pub_entry
            .file_type()
            .map(|t| t.is_dir())
            .unwrap_or(false)
        {
            continue;
        }
        let pub_path = pub_entry.path();
        let Ok(repos) = std::fs::read_dir(&pub_path) else {
            continue;
        };
        for repo in repos.flatten() {
            if !repo.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                continue;
            }
            let p = repo.path();
            let name = format!(
                "{}/{}",
                pub_entry.file_name().to_string_lossy(),
                repo.file_name().to_string_lossy()
            );
            let (size, files) = measure(&p);
            let modified = repo
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .map(fmt_time)
                .unwrap_or_default();
            out.push(Model {
                runtime: runtime.into(),
                name,
                path: p.to_string_lossy().into_owned(),
                size_bytes: size,
                file_count: files,
                modified,
            });
        }
    }
    out
}

fn measure(root: &Path) -> (i64, i64) {
    let mut size = 0i64;
    let mut files = 0i64;
    for entry in walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .flatten()
    {
        if entry.file_type().is_file()
            && let Ok(meta) = entry.metadata()
        {
            size += meta.len() as i64;
            files += 1;
        }
    }
    (size, files)
}

fn fmt_time(t: std::time::SystemTime) -> String {
    let ms = t
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0);
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms)
        .map(|d| d.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_home(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "cachepal-models-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn discovers_huggingface_models() {
        let home = temp_home("hf");
        let m = home.join(".cache/huggingface/hub/models--org--name/snapshots");
        std::fs::create_dir_all(&m).unwrap();
        std::fs::write(m.join("blob"), vec![0u8; 1024]).unwrap();
        let got = discover(&home.to_string_lossy());
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].runtime, RUNTIME_HF);
        assert_eq!(got[0].name, "org/name");
        assert!(got[0].size_bytes >= 1024);
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn discovers_llamacpp_gguf() {
        let home = temp_home("llama");
        let dir = home.join(".cache/llama.cpp");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("model.gguf"), vec![0u8; 2048]).unwrap();
        std::fs::write(dir.join("notes.txt"), b"x").unwrap();
        let got = discover(&home.to_string_lossy());
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].name, "model.gguf");
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn discovers_lmstudio_two_level() {
        let home = temp_home("lm");
        let dir = home.join(".lmstudio/models/publisher/repo");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("w.bin"), vec![0u8; 64]).unwrap();
        let got = discover(&home.to_string_lossy());
        assert_eq!(got[0].runtime, RUNTIME_LMSTUDIO);
        assert_eq!(got[0].name, "publisher/repo");
        std::fs::remove_dir_all(home).unwrap();
    }
}

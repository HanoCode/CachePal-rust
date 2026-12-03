//! 自研在线更新：复刻原项目 internal/update。
//! 更新源 → semver 比较 → HTTPS 下载 → SHA-256 → 平台签名 → 暂存 → 替换（失败回滚）。

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use reqwest::Url;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};

const DEFAULT_FEED: &str = "https://cachepal.ecod.cc/api/latest";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Asset {
    pub url: String,
    pub size: i64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub assets: HashMap<String, Asset>,
}

pub fn feed() -> String {
    DEFAULT_FEED.to_string()
}

fn parse_url(raw: &str) -> Result<Url, String> {
    let url = Url::parse(raw).map_err(|e| format!("更新源地址无效：{e}"))?;
    let host = url.host_str().ok_or("更新源必须带有主机")?;
    let loopback = host == "127.0.0.1" || host == "::1" || host.eq_ignore_ascii_case("localhost");
    if url.scheme() != "https" && !(url.scheme() == "http" && loopback) {
        return Err(format!("更新源必须使用 HTTPS，拒绝 {}", url.scheme()));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("更新源地址不得内嵌用户名或密码".to_string());
    }
    Ok(url)
}

/// 三段数字 + 可选预发布标识；预发布排在同号正式版之前。
fn parse_version(input: &str) -> Option<([i64; 3], String)> {
    let value = input.trim().trim_start_matches('v');
    let value = value.split('+').next()?;
    let (core, pre) = match value.split_once('-') {
        Some((core, pre)) => (core, pre.to_string()),
        None => (value, String::new()),
    };
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let mut numbers = [0i64; 3];
    for (slot, part) in numbers.iter_mut().zip(parts) {
        *slot = part.parse().ok()?;
        if *slot < 0 {
            return None;
        }
    }
    Some((numbers, pre))
}

fn newer(a: &str, b: &str) -> bool {
    let (Some((left, left_pre)), Some((right, right_pre))) = (parse_version(a), parse_version(b))
    else {
        return false;
    };
    if left != right {
        return left
            .iter()
            .zip(right.iter())
            .find(|(x, y)| x != y)
            .is_some_and(|(x, y)| x > y);
    }
    match (left_pre.is_empty(), right_pre.is_empty()) {
        (true, false) => true,
        (false, true) => false,
        (false, false) => left_pre > right_pre,
        (true, true) => false,
    }
}

fn asset_name() -> &'static str {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    return "CachePal-windows-amd64.exe";
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    return "CachePal-windows-arm64.exe";
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    return "CachePal-darwin-arm64.zip";
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    return "CachePal-darwin-amd64.zip";
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    return "";
}

fn self_path() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(fs::canonicalize(&exe).unwrap_or(exe))
}

fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let text = exe.to_string_lossy();
    let marker = ".app/Contents/MacOS/";
    let index = text.find(marker)?;
    Some(PathBuf::from(&text[..index + ".app".len()]))
}

fn writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".cachepal-write-test-{}", std::process::id()));
    fs::write(&probe, b"").is_ok() && fs::remove_file(&probe).is_ok()
}

#[tauri::command]
pub fn update_can_replace() -> bool {
    let Ok(exe) = self_path() else {
        return false;
    };
    #[cfg(target_os = "windows")]
    return writable(exe.parent().unwrap_or(Path::new(".")));
    #[cfg(target_os = "macos")]
    return bundle_of(&exe)
        .and_then(|bundle| bundle.parent().map(Path::to_path_buf))
        .is_some_and(|parent| writable(&parent));
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = exe;
        false
    }
}

async fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(600))
        .build()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn update_check() -> Result<Option<Release>, String> {
    let url = parse_url(&feed())?;
    let response = tokio::time::timeout(Duration::from_secs(15), client().await?.get(url).send())
        .await
        .map_err(|_| "连接更新源超时".to_string())?
        .map_err(|e| format!("无法连接更新源：{e}"))?;
    if !response.status().is_success() {
        return Err(format!("更新源返回 {}", response.status()));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|e| format!("读取更新信息失败：{e}"))?;
    if bytes.len() > 1 << 20 {
        return Err("更新信息过大".to_string());
    }
    let mut release: Release =
        serde_json::from_slice(&bytes).map_err(|e| format!("更新信息格式错误：{e}"))?;
    release.version = release.version.trim().trim_start_matches('v').to_string();
    if parse_version(&release.version).is_none() {
        return Err(format!("更新源的版本号无效：{}", release.version));
    }
    if newer(&release.version, env!("CARGO_PKG_VERSION")) {
        Ok(Some(release))
    } else {
        Ok(None)
    }
}

async fn download(app: &AppHandle, asset: &Asset, destination: &Path) -> Result<(), String> {
    if asset.url.is_empty() {
        return Err("更新源缺少下载地址".to_string());
    }
    if asset.sha256.is_empty() {
        return Err("更新源未提供校验值，已拒绝安装".to_string());
    }
    let url = parse_url(&asset.url)?;
    let mut last_error = String::new();
    for attempt in 0..3 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_secs(attempt as u64 * 2)).await;
        }
        match fetch(app, &url, asset, destination).await {
            Ok(()) => return Ok(()),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

async fn fetch(
    app: &AppHandle,
    url: &Url,
    asset: &Asset,
    destination: &Path,
) -> Result<(), String> {
    use futures_util::StreamExt;

    let response = client()
        .await?
        .get(url.clone())
        .send()
        .await
        .map_err(|e| format!("下载失败：{e}"))?;
    if !response.status().is_success() {
        return Err(format!("下载失败：{}", response.status()));
    }
    let total = response
        .content_length()
        .unwrap_or(asset.size.max(0) as u64);
    let mut file = fs::File::create(destination).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut stream = response.bytes_stream();
    let mut done = 0u64;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| e.to_string())?;
        file.write_all(&chunk).map_err(|e| e.to_string())?;
        hasher.update(&chunk);
        done += chunk.len() as u64;
        let _ = app.emit(
            "update:progress",
            serde_json::json!({ "done": done, "total": total }),
        );
    }
    file.flush().map_err(|e| e.to_string())?;
    let digest = hex::encode(hasher.finalize());
    if !digest.eq_ignore_ascii_case(&asset.sha256) {
        let _ = fs::remove_file(destination);
        return Err("安装包校验失败（SHA-256 不一致），已丢弃".to_string());
    }
    verify_download_signature(destination)?;
    Ok(())
}

/// SHA-256 来自更新源，只能防传输损坏；平台签名把信任锚点提升到证书。
fn verify_download_signature(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        if !path
            .to_string_lossy()
            .to_ascii_lowercase()
            .ends_with(".exe")
        {
            return Ok(());
        }
        verify_windows_signature(path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        Ok(())
    }
}

#[cfg(target_os = "windows")]
fn verify_windows_signature(path: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let full = fs::canonicalize(path).map_err(|e| e.to_string())?;
    let script = format!(
        "$ErrorActionPreference='Stop'; $s = Get-AuthenticodeSignature -LiteralPath '{}'; if ($s.Status -ne 'Valid') {{ Write-Output ('BADSTATUS:' + $s.Status); exit 1 }}; Write-Output ('OK:' + $s.SignerCertificate.Subject)",
        full.to_string_lossy().replace('\'', "''")
    );
    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("安装包签名校验失败：{e}"))?;
    let text = String::from_utf8_lossy(&output).trim().to_string();
    if !output.status.success() {
        return Err(format!("安装包签名校验失败（{text}）"));
    }
    if !text.starts_with("OK:") {
        return Err(format!("安装包签名无效：{text}"));
    }
    Ok(())
}

fn verify_bundle_signature(app: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let output = Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(app)
            .output()
            .map_err(|e| format!("签名校验失败：{e}"))?;
        if !output.status.success() {
            return Err(format!(
                "签名校验失败：{}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        let info = Command::new("/usr/bin/codesign")
            .args(["-dv", "--verbose=4"])
            .arg(app)
            .output()
            .map_err(|e| format!("读取签名信息失败：{e}"))?;
        let text = String::from_utf8_lossy(&info.stdout);
        let team = text
            .lines()
            .find_map(|line| line.trim().strip_prefix("TeamIdentifier="));
        match team {
            Some(team) if !team.is_empty() && team != "not set" => Ok(()),
            _ => Err("安装包没有 TeamIdentifier，拒绝安装".to_string()),
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        Ok(())
    }
}

/// 下载到可替换位置：Windows 为 exe 同目录 .new；macOS 解压为 CachePal.app。
#[tauri::command]
pub async fn update_stage(app: AppHandle, release: Release) -> Result<String, String> {
    let name = asset_name();
    if name.is_empty() {
        return Err("当前平台暂不支持自动更新".to_string());
    }
    let asset = release.assets.get(name).ok_or_else(|| {
        format!(
            "版本 {} 没有适用于本机的安装包（{}）",
            release.version, name
        )
    })?;
    let exe = self_path()?;

    #[cfg(target_os = "windows")]
    {
        let parent = exe.parent().unwrap_or(Path::new("."));
        if !writable(parent) {
            return Err("没有权限替换程序所在的文件夹，请到下载页手动下载新版本".to_string());
        }
        let staged = exe.with_extension("exe.new");
        download(&app, asset, &staged).await?;
        Ok(staged.to_string_lossy().to_string())
    }

    #[cfg(target_os = "macos")]
    {
        let bundle = bundle_of(&exe)
            .ok_or("当前不是从 .app 启动，无法自动更新，请到下载页手动下载".to_string())?;
        let parent = bundle.parent().ok_or("无法定位应用所在目录".to_string())?;
        if !writable(parent) {
            return Err("没有权限替换程序所在的文件夹，请到下载页手动下载新版本".to_string());
        }
        let dir = parent.join(format!(".cachepal-update-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let zip = dir.join(name);
        if let Err(error) = download(&app, asset, &zip).await {
            let _ = fs::remove_dir_all(&dir);
            return Err(error);
        }
        let out = dir.join("app");
        let unpack = Command::new("ditto")
            .args(["-x", "-k"])
            .arg(&zip)
            .arg(&out)
            .output()
            .map_err(|e| format!("解压失败：{e}"))?;
        if !unpack.status.success() {
            let _ = fs::remove_dir_all(&dir);
            return Err(format!(
                "解压失败：{}",
                String::from_utf8_lossy(&unpack.stderr).trim()
            ));
        }
        let staged = out.join("CachePal.app");
        if let Err(error) = verify_bundle_signature(&staged) {
            let _ = fs::remove_dir_all(&dir);
            return Err(error);
        }
        Ok(staged.to_string_lossy().to_string())
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (app, asset, exe);
        Err("当前平台暂不支持自动更新".to_string())
    }
}

/// 替换当前程序；任一步失败都把旧版本放回原位。
#[tauri::command]
pub fn update_install(staged: String) -> Result<(), String> {
    let staged = PathBuf::from(staged);
    if !staged.exists() {
        return Err("待安装包不存在".to_string());
    }
    let exe = self_path()?;

    #[cfg(target_os = "windows")]
    {
        let old = exe.with_extension("exe.old");
        let _ = fs::remove_file(&old);
        fs::rename(&exe, &old).map_err(|e| format!("无法挪开当前程序：{e}"))?;
        if let Err(error) = fs::rename(&staged, &exe) {
            let _ = fs::rename(&old, &exe);
            return Err(format!("无法放入新版本：{error}"));
        }
        let _ = fs::remove_file(&old);
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        let bundle = bundle_of(&exe)
            .ok_or("当前不是从 .app 启动，无法自动更新，请到下载页手动下载".to_string())?;
        let old = bundle.with_extension("app.old");
        let _ = fs::remove_dir_all(&old);
        fs::rename(&bundle, &old).map_err(|e| format!("无法挪开当前程序：{e}"))?;
        if let Err(error) = fs::rename(&staged, &bundle) {
            let _ = fs::rename(&old, &bundle);
            return Err(format!("无法放入新版本：{error}"));
        }
        if let Some(dir) = staged.parent().and_then(Path::parent) {
            let _ = fs::remove_dir_all(dir);
        }
        Ok(())
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (staged, exe);
        Err("当前平台暂不支持自动更新".to_string())
    }
}

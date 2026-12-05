//! 隐私清理：浏览器缓存/历史/Cookies/站点数据、最近记录的可审计扫描，
//! 以及 Prepare → Confirm → Execute 事务链。Cookies 与站点数据必须二次确认；
//! 回收站不可用整体拒绝（不回退到直接删除）。

use crate::rule::Risk;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

/// 必须原样展示给用户的边界声明。
pub const BOUNDARY_NOTICE: &str =
    "仅清理本机能定位的浏览器缓存、历史、Cookies、站点数据与最近记录。";
pub const ERR_NOT_CONFIRMED: &str = "privacy: 清单未确认或确认与清单不一致";
pub const ERR_SECOND_CONFIRM: &str = "privacy: Cookies/站点数据需要二次确认";
pub const ERR_TRASH_UNAVAILABLE: &str = "privacy: 回收站不可用，拒绝清理（不回退到直接删除）";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    #[default]
    Cache,
    History,
    Cookies,
    SiteData,
    RecentFiles,
    Clipboard,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub app: String,
    pub category: Category,
    pub path: String,
    #[serde(rename = "sizeBytes")]
    pub size_bytes: i64,
    #[serde(rename = "fileCount")]
    pub file_count: i64,
    pub consequence: String,
    pub recovery: String,
    #[serde(rename = "requiresSecondConfirm")]
    pub requires_second_confirm: bool,
    pub risk: Risk,
    /// 非空表示该项被边界规则排除，只展示不提供清理。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub excluded: String,
    /// 该读取失败来自系统权限限制，可被 UI 转成授权引导。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub blocked_by_permission: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    #[serde(rename = "scanId")]
    pub scan_id: String,
    pub platform: String,
    #[serde(rename = "generatedAt")]
    pub generated_at: String,
    pub boundary: String,
    pub items: Vec<Item>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission: Option<PermissionIssue>,
}

/// 只读扫描中发现的权限限制；只驱动授权引导，不改变清理边界。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionIssue {
    pub kind: String,
    pub title: String,
    pub description: String,
    pub instructions: String,
    #[serde(rename = "canOpenSettings")]
    pub can_open_settings: bool,
    #[serde(
        rename = "affectedPaths",
        default,
        skip_serializing_if = "Vec::is_empty"
    )]
    pub affected_paths: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

pub const PERMISSION_KIND_FULL_DISK_ACCESS: &str = "fullDiskAccess";
pub const PERMISSION_KIND_FILE_ACCESS: &str = "fileAccess";

/// 目录级白名单项；只列目录级对象，不读单个凭据文件。
#[derive(Debug, Clone)]
pub struct CatalogItem {
    pub id: &'static str,
    pub app: &'static str,
    pub category: Category,
    pub path: String,
    pub risk: Risk,
    pub consequence: &'static str,
    pub second: bool,
}

/// macOS 平台的可定位隐私对象白名单。
pub fn platform_catalog(home: &str) -> Vec<CatalogItem> {
    let app_support = Path::new(home).join("Library/Application Support");
    let caches = Path::new(home).join("Library/Caches");
    vec![
        CatalogItem {
            id: "chrome-cache",
            app: "Chrome",
            category: Category::Cache,
            path: caches.join("Google/Chrome").to_string_lossy().into_owned(),
            risk: Risk::Safe,
            consequence: "浏览器缓存，下次访问自动重建",
            second: false,
        },
        CatalogItem {
            id: "chrome-history",
            app: "Chrome",
            category: Category::History,
            path: app_support
                .join("Google/Chrome/Default/History")
                .to_string_lossy()
                .into_owned(),
            risk: Risk::Confirm,
            consequence: "浏览历史记录，清理后浏览器历史不再显示",
            second: false,
        },
        CatalogItem {
            id: "chrome-cookies",
            app: "Chrome",
            category: Category::Cookies,
            path: app_support
                .join("Google/Chrome/Default/Cookies")
                .to_string_lossy()
                .into_owned(),
            risk: Risk::Confirm,
            consequence: "登录态 Cookie，清理后可能退出已登录站点",
            second: true,
        },
        CatalogItem {
            id: "chrome-site-data",
            app: "Chrome",
            category: Category::SiteData,
            path: app_support
                .join("Google/Chrome/Default/Local Storage")
                .to_string_lossy()
                .into_owned(),
            risk: Risk::Confirm,
            consequence: "站点本地存储，清理后站点偏好与登录态可能重置",
            second: true,
        },
        CatalogItem {
            id: "edge-cache",
            app: "Edge",
            category: Category::Cache,
            path: caches.join("Microsoft Edge").to_string_lossy().into_owned(),
            risk: Risk::Safe,
            consequence: "浏览器缓存，下次访问自动重建",
            second: false,
        },
        CatalogItem {
            id: "safari-cache",
            app: "Safari",
            category: Category::Cache,
            path: caches
                .join("com.apple.Safari")
                .to_string_lossy()
                .into_owned(),
            risk: Risk::Safe,
            consequence: "Safari 缓存，下次访问自动重建",
            second: false,
        },
        CatalogItem {
            id: "safari-history",
            app: "Safari",
            category: Category::History,
            path: Path::new(home)
                .join("Library/Safari/History.db")
                .to_string_lossy()
                .into_owned(),
            risk: Risk::Confirm,
            consequence: "Safari 浏览历史，清理后历史记录不再显示",
            second: false,
        },
        CatalogItem {
            id: "firefox-cache",
            app: "Firefox",
            category: Category::Cache,
            path: caches.join("Firefox").to_string_lossy().into_owned(),
            risk: Risk::Safe,
            consequence: "Firefox 缓存，下次访问自动重建",
            second: false,
        },
        CatalogItem {
            id: "recent-documents",
            app: "macOS",
            category: Category::RecentFiles,
            path: app_support
                .join("com.apple.sharedfilelist")
                .to_string_lossy()
                .into_owned(),
            risk: Risk::Confirm,
            consequence: "最近打开文档/应用列表，清理后不再显示历史入口",
            second: false,
        },
        CatalogItem {
            id: "clipboard",
            app: "macOS",
            category: Category::Clipboard,
            path: String::new(),
            risk: Risk::Protected,
            consequence: "剪贴板内容可能包含凭据；CachePal 不读取、不缓存、不清空",
            second: false,
        },
    ]
}

/// 隐私域排除边界：凭据 / token / AI 会话目录一律不提供清理。
pub fn is_excluded(path: &str) -> bool {
    let base = Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    for frag in [
        "password",
        "keychain",
        "credentials",
        "token",
        "secrets",
        "login data",
        "web data",
        "autofill",
        "session storage",
        "local storage",
        "indexeddb",
    ] {
        if base.contains(frag) {
            return true;
        }
    }
    let full = path.replace('\\', "/").to_ascii_lowercase();
    for frag in [
        "/.claude/",
        "/.codex/",
        "/.workbuddy/",
        "/.cachepal/quarantine/",
    ] {
        if full.contains(frag) {
            return true;
        }
    }
    false
}

/// 返回直接子项数量与递归总字节数。
pub fn measure_path(path: &Path) -> Result<(i64, i64), std::io::Error> {
    let fi = std::fs::symlink_metadata(path)?;
    if !fi.is_dir() {
        return Ok((1, fi.len() as i64));
    }
    let mut count = 0i64;
    let mut total = 0i64;
    for entry in walkdir::WalkDir::new(path).follow_links(false) {
        let entry = entry?;
        if entry.file_type().is_dir() {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            count += 1;
            total += meta.len() as i64;
        }
    }
    Ok((count, total))
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanItem {
    pub id: String,
    pub app: String,
    pub category: Category,
    pub path: String,
    #[serde(rename = "sizeBytes")]
    pub size_bytes: i64,
    #[serde(rename = "fileCount")]
    pub file_count: i64,
    pub consequence: String,
    #[serde(rename = "requiresSecondConfirm")]
    pub requires_second_confirm: bool,
    #[serde(skip)]
    pub identity: Vec<crate::identity::FileIdentity>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub id: String,
    #[serde(rename = "scanId")]
    pub scan_id: String,
    #[serde(rename = "createdAt")]
    pub created_at: chrono::DateTime<chrono::Utc>,
    #[serde(rename = "expiresAt")]
    pub expires_at: chrono::DateTime<chrono::Utc>,
    pub boundary: String,
    pub items: Vec<PlanItem>,
    pub digest: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Confirmation {
    #[serde(rename = "planId")]
    pub plan_id: String,
    pub digest: String,
    #[serde(rename = "itemIds")]
    pub item_ids: Vec<String>,
    #[serde(rename = "secondConfirm")]
    pub second_confirm: bool,
    #[serde(rename = "confirmedAt")]
    pub confirmed_at: chrono::DateTime<chrono::Utc>,
}

/// 对清单可见内容做 sha256；确认绑定这一份清单。
pub fn plan_digest(p: &Plan) -> String {
    let mut h = Sha256::new();
    use std::fmt::Write as _;
    let _ = writeln!(HashWriter(&mut h), "{}|{}", p.id, p.scan_id);
    let mut items = p.items.clone();
    items.sort_by(|a, b| a.id.cmp(&b.id));
    for it in &items {
        let _ = writeln!(
            HashWriter(&mut h),
            "{}|{}|{}|{}|{}|{}",
            it.id,
            it.path,
            it.size_bytes,
            it.file_count,
            it.requires_second_confirm,
            category_name(it.category)
        );
    }
    format!("{:x}", h.finalize())
}

struct HashWriter<'a>(&'a mut Sha256);
impl std::fmt::Write for HashWriter<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.update(s.as_bytes());
        Ok(())
    }
}

fn category_name(c: Category) -> &'static str {
    match c {
        Category::Cache => "cache",
        Category::History => "history",
        Category::Cookies => "cookies",
        Category::SiteData => "siteData",
        Category::RecentFiles => "recentFiles",
        Category::Clipboard => "clipboard",
    }
}

/// 校验确认：digest 一致、未过期、勾选项非空。
pub fn verify_confirmation(
    p: &Plan,
    c: &Confirmation,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<(), String> {
    if c.plan_id != p.id || c.digest != p.digest || plan_digest(p) != p.digest {
        return Err(ERR_NOT_CONFIRMED.into());
    }
    if c.confirmed_at < p.created_at || now > p.expires_at {
        return Err(ERR_NOT_CONFIRMED.into());
    }
    if c.item_ids.is_empty() {
        return Err(ERR_NOT_CONFIRMED.into());
    }
    Ok(())
}

type NowFn = dyn Fn() -> chrono::DateTime<chrono::Utc> + Send;
type IdFn = dyn Fn(&str) -> String + Send;

/// 隐私引擎：扫描会话 + 清单会话。
pub struct Engine {
    now_fn: Mutex<Box<NowFn>>,
    id_fn: Mutex<Box<IdFn>>,
    scans: Mutex<HashMap<String, ScanResult>>,
    plans: Mutex<HashMap<String, Plan>>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        Self {
            now_fn: Mutex::new(Box::new(chrono::Utc::now)),
            id_fn: Mutex::new(Box::new(|prefix: &str| {
                format!(
                    "{prefix}-{}",
                    chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
                )
            })),
            scans: Mutex::new(HashMap::new()),
            plans: Mutex::new(HashMap::new()),
        }
    }

    fn now(&self) -> chrono::DateTime<chrono::Utc> {
        (self.now_fn.lock().unwrap_or_else(|e| e.into_inner()))()
    }

    fn id(&self, prefix: &str) -> String {
        (self.id_fn.lock().unwrap_or_else(|e| e.into_inner()))(prefix)
    }

    /// 扫描可定位的隐私对象；顺序稳定（平台白名单顺序即 UI 顺序）。
    pub fn scan(&self, home: &str) -> Result<ScanResult, String> {
        self.scan_with(home, &crate::scan::CancelToken::default(), None)
    }

    /// 可取消版本：每个隐私对象检查取消并报告进度。
    pub fn scan_with(
        &self,
        home: &str,
        cancel: &crate::scan::CancelToken,
        progress: Option<&dyn Fn(usize, usize, &str)>,
    ) -> Result<ScanResult, String> {
        if home.is_empty() {
            return Err("privacy: 无法定位用户目录".into());
        }
        let mut out = ScanResult {
            scan_id: self.id("privacy-scan"),
            platform: platform_name().to_string(),
            generated_at: self.now().to_rfc3339(),
            boundary: BOUNDARY_NOTICE.into(),
            items: Vec::new(),
            permission: None,
        };
        let mut permission_paths = Vec::new();
        let mut permission_detail = String::new();
        let defs = platform_catalog(home);
        let total = defs.len();
        for (index, def) in defs.into_iter().enumerate() {
            if cancel.is_cancelled() {
                return Err("cancelled".into());
            }
            if let Some(report) = progress {
                report(index, total, &def.path);
            }
            let mut item = Item {
                id: def.id.into(),
                app: def.app.into(),
                category: def.category,
                path: def.path.clone(),
                consequence: def.consequence.into(),
                recovery: "移入系统回收站，可在历史页撤销".into(),
                requires_second_confirm: def.second,
                risk: def.risk,
                ..Item::default()
            };
            if def.category == Category::Clipboard {
                item.excluded =
                    "剪贴板内容可能包含凭据且无法进入回收站；CachePal 不读取、不缓存、不清空"
                        .into();
            } else if is_excluded(&def.path) {
                item.excluded = "命中隐私域排除边界（凭据 / token / AI 会话）".into();
            } else {
                match measure_path(Path::new(&def.path)) {
                    Ok((n, size)) => {
                        item.file_count = n;
                        item.size_bytes = size;
                    }
                    Err(e) => {
                        item.excluded = format!("无法读取：{e}");
                        if is_permission_error(&e) {
                            item.blocked_by_permission = true;
                            item.excluded = format!("需要相关权限：{e}");
                            permission_paths.push(def.path.clone());
                            if permission_detail.is_empty() {
                                permission_detail = e.to_string();
                            }
                        }
                    }
                }
            }
            out.items.push(item);
        }
        if let Some(report) = progress {
            report(total, total, "完成");
        }
        if !permission_paths.is_empty() {
            out.permission = Some(new_permission_issue(permission_paths, permission_detail));
        }
        if let Ok(mut scans) = self.scans.lock() {
            scans.insert(out.scan_id.clone(), out.clone());
        }
        Ok(out)
    }

    /// 从一次扫描生成结构化清单；被排除项与零字节项不进入清单。
    pub fn prepare(&self, scan_id: &str, only: &[String]) -> Result<Plan, String> {
        let scans = self
            .scans
            .lock()
            .map_err(|_| "privacy: 状态锁失效".to_string())?;
        let scan = scans
            .get(scan_id)
            .ok_or_else(|| format!("privacy: 扫描 {scan_id} 不存在或已过期，请重新扫描"))?;
        let allowed: std::collections::HashSet<&str> = only.iter().map(|s| s.as_str()).collect();
        let now = self.now();
        let mut p = Plan {
            id: self.id("privacy-plan"),
            scan_id: scan_id.to_string(),
            created_at: now,
            expires_at: now + chrono::Duration::minutes(2),
            boundary: BOUNDARY_NOTICE.into(),
            items: Vec::new(),
            digest: String::new(),
        };
        for it in &scan.items {
            if !it.excluded.is_empty() || it.size_bytes <= 0 {
                continue;
            }
            if !allowed.is_empty() && !allowed.contains(it.id.as_str()) {
                continue;
            }
            p.items.push(PlanItem {
                id: it.id.clone(),
                app: it.app.clone(),
                category: it.category,
                path: it.path.clone(),
                size_bytes: it.size_bytes,
                file_count: it.file_count,
                consequence: it.consequence.clone(),
                requires_second_confirm: it.requires_second_confirm,
                identity: vec![crate::identity::capture(Path::new(&it.path))],
            });
        }
        p.digest = plan_digest(&p);
        if let Ok(mut plans) = self.plans.lock() {
            plans.insert(p.id.clone(), p.clone());
        }
        Ok(p)
    }

    /// 对清单中勾选的项生成确认；含 Cookies/站点数据时 second_confirm 必须为 true。
    pub fn confirm(
        &self,
        plan_id: &str,
        item_ids: Vec<String>,
        second_confirm: bool,
    ) -> Result<Confirmation, String> {
        let plans = self
            .plans
            .lock()
            .map_err(|_| "privacy: 状态锁失效".to_string())?;
        let p = plans
            .get(plan_id)
            .ok_or_else(|| format!("privacy: 清单 {plan_id} 不存在，请重新生成"))?;
        if item_ids.is_empty() {
            return Err("privacy: 未勾选任何项目".into());
        }
        let mut second_set = HashMap::new();
        for it in &p.items {
            second_set.insert(it.id.as_str(), it.requires_second_confirm);
        }
        let mut needs_second = false;
        for id in &item_ids {
            let Some(needs) = second_set.get(id.as_str()) else {
                return Err(format!("privacy: 项目 {id} 不在清单中"));
            };
            if *needs {
                needs_second = true;
            }
        }
        if needs_second && !second_confirm {
            return Err(ERR_SECOND_CONFIRM.into());
        }
        Ok(Confirmation {
            plan_id: plan_id.to_string(),
            digest: p.digest.clone(),
            item_ids,
            second_confirm,
            confirmed_at: self.now(),
        })
    }

    pub fn plan(&self, plan_id: &str) -> Option<Plan> {
        self.plans.lock().ok()?.get(plan_id).cloned()
    }

    pub fn scan_result(&self, scan_id: &str) -> Option<ScanResult> {
        self.scans.lock().ok()?.get(scan_id).cloned()
    }
}

/// 一次只读扫描中发现的权限限制 → 授权引导。
pub fn new_permission_issue(paths: Vec<String>, detail: String) -> PermissionIssue {
    let full_disk = paths.iter().any(|p| p.starts_with("/Library/"));
    PermissionIssue {
        kind: if full_disk {
            PERMISSION_KIND_FULL_DISK_ACCESS.into()
        } else {
            PERMISSION_KIND_FILE_ACCESS.into()
        },
        title: "需要系统权限才能读取".into(),
        description: "部分隐私项位于受保护目录，CachePal 读不到就不会把它们列入清理清单。".into(),
        instructions: "在「系统设置 → 隐私与安全性 → 完全磁盘访问权限」中授权后重新扫描。".into(),
        can_open_settings: true,
        affected_paths: paths,
        detail,
    }
}

/// 判断错误是否为系统权限限制。
pub fn is_permission_error(e: &std::io::Error) -> bool {
    matches!(e.kind(), std::io::ErrorKind::PermissionDenied)
        || e.raw_os_error() == Some(1)
        || e.raw_os_error() == Some(13)
}

/// 当前平台的稳定标识。
pub fn platform_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    }
}

/// 清单有效期（与 Go 一致：2 分钟）。
pub const PLAN_TTL: Duration = Duration::from_secs(120);

/// 执行结果的一行。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultItem {
    pub id: String,
    pub path: String,
    /// skipped | moved | failed
    pub status: String,
    #[serde(default)]
    pub moved: i64,
    #[serde(default)]
    pub error: String,
}

/// 一次隐私清理的执行结果。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteResult {
    #[serde(rename = "taskId")]
    pub task_id: String,
    #[serde(rename = "planId")]
    pub plan_id: String,
    #[serde(rename = "startedAt")]
    pub started_at: String,
    #[serde(rename = "finishedAt")]
    pub finished_at: String,
    pub items: Vec<ResultItem>,
    #[serde(rename = "freedBytes")]
    pub freed_bytes: i64,
    pub restorable: bool,
}

impl Engine {
    /// 只在有效确认下执行；确认缺失/过期/digest 不符时整体拒绝。
    pub fn execute(&self, c: &Confirmation) -> Result<ExecuteResult, String> {
        let plan = self
            .plan(&c.plan_id)
            .ok_or_else(|| ERR_NOT_CONFIRMED.to_string())?;
        verify_confirmation(&plan, c, chrono::Utc::now())?;
        let picked: std::collections::HashSet<&str> =
            c.item_ids.iter().map(|s| s.as_str()).collect();
        let mut cands = Vec::new();
        let mut items = Vec::new();
        for it in &plan.items {
            if !picked.contains(it.id.as_str()) {
                continue;
            }
            cands.push(crate::scan::Candidate {
                rule_id: format!("privacy:{}", it.id),
                name: format!("{}/{}", it.app, category_name(it.category)),
                risk: crate::rule::Risk::Confirm,
                category: category_name(it.category).to_string(),
                paths: vec![it.path.clone()],
                size_bytes: it.size_bytes,
                item_count: it.file_count,
                impact: it.consequence.clone(),
                identities: it.identity.clone(),
                ..crate::scan::Candidate::empty()
            });
            items.push(ResultItem {
                id: it.id.clone(),
                path: it.path.clone(),
                status: "skipped".into(),
                ..ResultItem::default()
            });
        }
        let started = chrono::Utc::now();
        let options = crate::clean::CleanOptions {
            confirm_measure_only: false,
            ..Default::default()
        };
        let policy = crate::safety::Policy::new(
            &dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from("~")),
            &crate::rule::builtin_registry(),
            false,
        );
        let bin = crate::trash::SystemTrash;
        let results = crate::clean::execute(
            &cands,
            &options,
            crate::clean::Method::Trash,
            false,
            &policy,
            &bin,
        );
        let mut out = ExecuteResult {
            task_id: format!(
                "privacy-task-{}",
                started.timestamp_nanos_opt().unwrap_or_default()
            ),
            plan_id: plan.id.clone(),
            started_at: started.to_rfc3339(),
            finished_at: chrono::Utc::now().to_rfc3339(),
            items,
            freed_bytes: 0,
            restorable: true,
        };
        for item in &mut out.items {
            let key = format!("privacy:{}", item.id);
            let Some(r) = results.iter().find(|r| r.rule_id == key) else {
                item.error = "执行器未返回结果".into();
                continue;
            };
            item.moved = r.moved.len() as i64;
            if r.skipped.iter().any(|s| !s.reason.is_empty()) && r.moved.is_empty() {
                item.status = "failed".into();
                item.error = r.skipped[0].reason.clone();
                out.restorable = false;
            } else if !r.moved.is_empty() {
                item.status = "moved".into();
                out.freed_bytes += r.freed_bytes;
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_home(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "cachepal-privacy-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn exclusion_blocks_credentials_and_agent_sessions() {
        assert!(is_excluded(
            "/Users/x/Library/Application Support/Chrome/Default/Login Data"
        ));
        assert!(is_excluded("/Users/x/.claude/projects/a.jsonl"));
        assert!(is_excluded("/Users/x/.cachepal/quarantine/x"));
        assert!(!is_excluded("/Users/x/Library/Caches/Google/Chrome"));
    }

    #[test]
    fn catalog_covers_browsers_and_clipboard() {
        let home = "/Users/test";
        let cat = platform_catalog(home);
        assert!(cat.iter().any(|c| c.id == "chrome-cache"));
        assert!(cat.iter().any(|c| c.id == "chrome-cookies" && c.second));
        let clipboard = cat.iter().find(|c| c.id == "clipboard").unwrap();
        assert_eq!(clipboard.category, Category::Clipboard);
        assert!(clipboard.path.is_empty());
    }

    #[test]
    fn scan_prepare_confirm_flow() {
        let home = temp_home("flow");
        let cache = home.join("Library/Caches/Google/Chrome");
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(cache.join("data"), vec![0u8; 2048]).unwrap();
        let engine = Engine::new();
        let scan = engine.scan(&home.to_string_lossy()).unwrap();
        assert!(!scan.items.is_empty());
        let chrome = scan.items.iter().find(|i| i.id == "chrome-cache").unwrap();
        assert!(chrome.size_bytes > 0);
        assert!(chrome.excluded.is_empty());
        // 剪贴板永远排除。
        let clip = scan.items.iter().find(|i| i.id == "clipboard").unwrap();
        assert!(!clip.excluded.is_empty());

        let plan = engine.prepare(&scan.scan_id, &[]).unwrap();
        assert!(plan.items.iter().all(|i| i.size_bytes > 0));
        assert!(!plan.digest.is_empty());

        // 勾选不在清单中的项 → 拒绝。
        assert!(
            engine
                .confirm(&plan.id, vec!["nope".into()], false)
                .is_err()
        );
        // 空勾选 → 拒绝。
        assert!(engine.confirm(&plan.id, vec![], false).is_err());
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn second_confirm_required_for_cookies() {
        let home = temp_home("second");
        let cookies = home.join("Library/Application Support/Google/Chrome/Default/Cookies");
        std::fs::create_dir_all(cookies.parent().unwrap()).unwrap();
        std::fs::write(&cookies, vec![0u8; 128]).unwrap();
        let engine = Engine::new();
        let scan = engine.scan(&home.to_string_lossy()).unwrap();
        let plan = engine.prepare(&scan.scan_id, &[]).unwrap();
        let cookie = plan
            .items
            .iter()
            .find(|i| i.id == "chrome-cookies")
            .unwrap();
        assert!(cookie.requires_second_confirm);
        assert_eq!(
            engine
                .confirm(&plan.id, vec!["chrome-cookies".into()], false)
                .unwrap_err(),
            ERR_SECOND_CONFIRM
        );
        assert!(
            engine
                .confirm(&plan.id, vec!["chrome-cookies".into()], true)
                .is_ok()
        );
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn confirmation_digest_mismatch_rejected() {
        let home = temp_home("digest");
        let cache = home.join("Library/Caches/Google/Chrome");
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(cache.join("data"), vec![0u8; 64]).unwrap();
        let engine = Engine::new();
        let scan = engine.scan(&home.to_string_lossy()).unwrap();
        let plan = engine.prepare(&scan.scan_id, &[]).unwrap();
        let mut c = engine
            .confirm(&plan.id, vec!["chrome-cache".into()], false)
            .unwrap();
        c.digest = "tampered".into();
        assert_eq!(
            verify_confirmation(&plan, &c, chrono::Utc::now()).unwrap_err(),
            ERR_NOT_CONFIRMED
        );
        std::fs::remove_dir_all(home).unwrap();
    }
}

//! 上游记录与本机应用的匹配链路。
//!
//! 实测结论：macOS 上 bundle ID 与 cask token 几乎从不相等，所以 bundle ID
//! 不能作主键；cask token 做纯子串匹配会误命中；winget 的 PackageName 与
//! Windows 注册表 DisplayName 高度一致，PackageIdentifier 与 Uninstall 子键名
//! 精确相等，优先级更高。因此匹配分级、逐级降级，置信度随结果返回。

use super::{Catalog, Cask, Kind, Winget};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// 本机应用与上游记录匹配的可靠程度（只用于展示与排序）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchConfidence {
    /// 注册表标识 / 包标识精确相等。
    Exact,
    /// 归一化后的名称完全相等，或 bundle ID 出现在 cask 声明的 app 名中。
    High,
    /// 发布商 + 名称归一化相等。
    Medium,
    /// 没有匹配。
    None,
}

impl MatchConfidence {
    /// 置信度的可比高低（越大越可信）。
    pub fn rank(&self) -> i32 {
        match self {
            MatchConfidence::Exact => 3,
            MatchConfidence::High => 2,
            MatchConfidence::Medium => 1,
            MatchConfidence::None => 0,
        }
    }
}

/// 一次匹配结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Match {
    pub kind: Kind,
    /// cask token 或 winget PackageIdentifier。
    pub id: String,
    /// 上游展示名。
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub desc: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub homepage: String,
    pub confidence: MatchConfidence,
    /// 该记录声明的残留路径（只有 cask 有）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub zap: Vec<String>,
}

/// 一次匹配查询的输入。字段都可为空，按优先级逐级尝试。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Query {
    /// macOS 的 CFBundleIdentifier。
    #[serde(default)]
    pub bundle_id: String,
    /// .app 文件名（不含后缀）或 Windows 的 DisplayName。
    #[serde(default)]
    pub app_name: String,
    /// Windows 注册表 Publisher（可选）。
    #[serde(default)]
    pub publisher: String,
    /// Windows 注册表 Uninstall 子键名（即 PSChildName）。
    #[serde(default)]
    pub registry_key: String,
}

/// 名称分词（按字母数字与常见分隔符切分）。
fn name_tokens(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_lowercase())
        .collect()
}

/// 名称归一化：分词后去重排序，得到与顺序无关的比较键。
pub fn normalize_name(s: &str) -> String {
    let mut tokens = name_tokens(s);
    tokens.sort();
    tokens.dedup();
    tokens.join(" ")
}

/// 运行时索引：构建一次，之后只读，可并发查询。
#[derive(Debug, Clone, Default)]
pub struct Index {
    /// PackageIdentifier 小写 → winget 记录。
    winget_by_id: HashMap<String, Winget>,
    /// 归一化 PackageName → winget 记录。
    winget_by_name: HashMap<String, Winget>,
    /// 「发布商首段 + 名称」归一化 → winget 记录。
    winget_by_pub_name: HashMap<String, Winget>,
    /// 归一化后的 .app 名称 → cask 记录。
    cask_by_app: HashMap<String, Cask>,
    /// 小写 token → cask 记录。
    cask_by_token: HashMap<String, Cask>,
}

impl Index {
    pub fn build(c: &Catalog) -> Self {
        let mut idx = Index::default();
        for w in &c.winget {
            let id = w.id.to_lowercase();
            idx.winget_by_id.entry(id).or_insert_with(|| w.clone());
            let key = normalize_name(&w.name);
            if !key.is_empty() {
                idx.winget_by_name.entry(key).or_insert_with(|| w.clone());
            }
            if !w.publisher.is_empty() {
                // 键是「发布商标识首段 + 包名」：PackageIdentifier 首段（如
                // "Microsoft"）为主，Publisher 首词备用（如 "Mozilla"）。
                let mut keys = vec![w
                    .id
                    .split_once('.')
                    .map(|(a, _)| a.to_string())
                    .unwrap_or_default()];
                if let Some(first) = w.publisher.split_whitespace().next() {
                    keys.push(first.to_string());
                }
                for prefix in keys {
                    let key = normalize_name(&format!("{prefix} {}", w.name));
                    if !key.is_empty() {
                        idx.winget_by_pub_name
                            .entry(key)
                            .or_insert_with(|| w.clone());
                    }
                }
            }
        }
        for cask in &c.casks {
            let token = cask.token.to_lowercase();
            idx.cask_by_token
                .entry(token)
                .or_insert_with(|| cask.clone());
            for app in &cask.apps {
                let key = normalize_name(app);
                if !key.is_empty() {
                    idx.cask_by_app.entry(key).or_insert_with(|| cask.clone());
                }
            }
            // cask 自身的展示名也可命中。
            let key = normalize_name(&cask.name);
            if !key.is_empty() {
                idx.cask_by_app.entry(key).or_insert_with(|| cask.clone());
            }
        }
        idx
    }

    /// 主平台未命中时尝试另一套链路；两级命中都要求置信度至少 medium。
    pub fn lookup(&self, platform: &str, q: &Query) -> Option<Match> {
        if platform == "windows" {
            return self
                .lookup_windows(q)
                .or_else(|| self.lookup_darwin(q));
        }
        self.lookup_darwin(q).or_else(|| self.lookup_windows(q))
    }

    fn lookup_darwin(&self, q: &Query) -> Option<Match> {
        // 第一级：bundle ID 与 cask token 精确相等。
        let bid = q.bundle_id.trim().to_lowercase();
        if !bid.is_empty()
            && let Some(cask) = self.cask_by_token.get(&bid)
        {
            return Some(cask_match(cask, MatchConfidence::Exact));
        }
        // 第二级：.app 名称归一化完全相等（刻意不做包含匹配：宁可漏配，不可错配）。
        let name = q.app_name.trim().trim_end_matches(".app");
        let key = normalize_name(name);
        if !key.is_empty()
            && let Some(cask) = self.cask_by_app.get(&key)
        {
            return Some(cask_match(cask, MatchConfidence::High));
        }
        None
    }

    fn lookup_windows(&self, q: &Query) -> Option<Match> {
        let display = q.app_name.trim();
        let registry_key = if q.registry_key.trim().is_empty() {
            q.bundle_id.trim()
        } else {
            q.registry_key.trim()
        };
        if !registry_key.is_empty()
            && let Some(w) = self.winget_by_id.get(&registry_key.to_lowercase())
        {
            return Some(winget_match(w, MatchConfidence::Exact));
        }
        let key = normalize_name(display);
        if !key.is_empty() {
            if let Some(w) = self.winget_by_name.get(&key) {
                return Some(winget_match(w, MatchConfidence::High));
            }
            // 「发布商首段 + DisplayName」拼合后命中包名。
            for prefix in publisher_prefixes(q) {
                let key = normalize_name(&format!("{prefix} {display}"));
                if key.is_empty() {
                    continue;
                }
                if let Some(w) = self.winget_by_pub_name.get(&key) {
                    return Some(winget_match(w, MatchConfidence::High));
                }
                if let Some(w) = self.winget_by_name.get(&key) {
                    return Some(winget_match(w, MatchConfidence::High));
                }
            }
        }
        None
    }
}

/// 可用于拼「发布商 + 名称」的候选前缀：注册表 Publisher 首词与子键名首段。
fn publisher_prefixes(q: &Query) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |s: &str| {
        let s = s.trim();
        if s.is_empty() {
            return;
        }
        if !out.iter().any(|x| x.eq_ignore_ascii_case(s)) {
            out.push(s.to_string());
        }
    };
    if let Some(first) = q.publisher.split_whitespace().next() {
        add(first);
    }
    let mut key = q.registry_key.trim().to_string();
    if key.is_empty() {
        key = q.bundle_id.trim().to_string();
    }
    if let Some((head, _)) = key.split_once('.')
        && !head.is_empty()
    {
        add(head);
    }
    out
}

fn cask_match(cask: &Cask, conf: MatchConfidence) -> Match {
    Match {
        kind: Kind::Cask,
        id: cask.token.clone(),
        name: cask.name.clone(),
        desc: cask.desc.clone(),
        homepage: String::new(),
        confidence: conf,
        zap: cask.zap.clone(),
    }
}

fn winget_match(w: &Winget, conf: MatchConfidence) -> Match {
    Match {
        kind: Kind::Winget,
        id: w.id.clone(),
        name: w.name.clone(),
        desc: w.short_desc.clone(),
        homepage: w.homepage.clone(),
        confidence: conf,
        zap: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Index {
        let c = Catalog {
            version: 1,
            built_at: "2026-01-01".into(),
            casks: vec![Cask {
                token: "aldente".into(),
                name: "AlDente".into(),
                apps: vec!["AlDente".into()],
                desc: "A better way to manage your Mac".into(),
                zap: vec!["~/Library/Caches/com.apphousekitchen.aldente-pro".into()],
            }],
            winget: vec![Winget {
                id: "Microsoft.VisualStudioCode".into(),
                name: "Microsoft Visual Studio Code".into(),
                publisher: "Microsoft Corporation".into(),
                short_desc: "Code editing. Redefined.".into(),
                homepage: "https://code.visualstudio.com/".into(),
            }],
        };
        Index::build(&c)
    }

    #[test]
    fn darwin_lookup_matches_app_name() {
        let idx = fixture();
        let m = idx
            .lookup(
                "darwin",
                &Query {
                    app_name: "AlDente.app".into(),
                    ..Query::default()
                },
            )
            .expect("应命中 cask");
        assert_eq!(m.id, "aldente");
        assert_eq!(m.confidence, MatchConfidence::High);
        assert_eq!(m.zap.len(), 1);
    }

    #[test]
    fn windows_lookup_prefers_exact_registry_key() {
        let idx = fixture();
        let m = idx
            .lookup(
                "windows",
                &Query {
                    app_name: "Visual Studio Code".into(),
                    registry_key: "Microsoft.VisualStudioCode".into(),
                    ..Query::default()
                },
            )
            .expect("应命中 winget");
        assert_eq!(m.id, "Microsoft.VisualStudioCode");
        assert_eq!(m.confidence, MatchConfidence::Exact);
    }

    #[test]
    fn publisher_prefix_fallback_matches_package_name() {
        let idx = fixture();
        let m = idx
            .lookup(
                "windows",
                &Query {
                    app_name: "Visual Studio Code".into(),
                    publisher: "Microsoft".into(),
                    ..Query::default()
                },
            )
            .expect("应命中 winget");
        assert_eq!(m.confidence, MatchConfidence::High);
        assert_eq!(m.id, "Microsoft.VisualStudioCode");
    }

    #[test]
    fn unrelated_app_does_not_match() {
        let idx = fixture();
        assert!(
            idx.lookup(
                "darwin",
                &Query {
                    app_name: "Totally Different".into(),
                    ..Query::default()
                }
            )
            .is_none()
        );
    }
}

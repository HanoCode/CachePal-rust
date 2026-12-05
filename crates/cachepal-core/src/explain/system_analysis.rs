//! 系统分析：类型化分析请求 → 建议列表。AI 失败时返回内置降级建议，
//! 绝不返回空成功。

use super::client::{AiClient, ask_text};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnalysisType {
    #[serde(rename = "startup/slow")]
    StartupSlow,
    #[serde(rename = "performance/bottleneck")]
    PerformanceBottleneck,
    #[serde(rename = "memory/optimize")]
    MemoryOptimize,
    #[serde(rename = "battery/optimize")]
    BatteryOptimize,
    #[serde(rename = "cleanup/safe")]
    CleanupSafe,
    #[serde(rename = "storage/low")]
    StorageLow,
    #[serde(rename = "optimization/performance")]
    Optimization,
    #[serde(rename = "privacy/security")]
    Privacy,
    #[serde(rename = "apps/uninstall")]
    AppsUninstall,
    #[serde(rename = "network/optimize")]
    NetworkOptimize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemAnalysisContext {
    #[serde(rename = "analysisType")]
    pub analysis_type: Option<AnalysisType>,
    #[serde(rename = "userContext")]
    pub user_context: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Suggestion {
    pub title: String,
    pub description: String,
    /// navigate_to | run_scan | show_details | apply_optimization
    pub action: String,
    /// 目标页面/功能。
    pub target: String,
    /// 置信度 0-100。
    pub confidence: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemAnalysisResult {
    pub analysis: String,
    #[serde(default)]
    pub suggestions: Vec<Suggestion>,
    #[serde(default)]
    pub metrics: HashMap<String, Value>,
    /// "ai" | "rule"：结果来自模型还是内置降级建议。
    #[serde(default)]
    pub source: String,
}

fn s(title: &str, description: &str, action: &str, target: &str, confidence: i64) -> Suggestion {
    Suggestion {
        title: title.into(),
        description: description.into(),
        action: action.into(),
        target: target.into(),
        confidence,
    }
}

/// 内置降级建议（与 Go MockSystemAnalyzer 的建议集一致）。
pub fn fallback_recommendations(analysis_type: Option<AnalysisType>) -> SystemAnalysisResult {
    match analysis_type {
        Some(AnalysisType::StartupSlow) => SystemAnalysisResult {
            source: "rule".into(),
            analysis: "检测到多个非必要启动项，建议复核不常用的启动应用。".into(),
            suggestions: vec![
                s(
                    "优化启动项",
                    "禁用非必要的启动项，加快登录速度",
                    "navigate_to",
                    "startup",
                    85,
                ),
                s(
                    "清理开机缓存",
                    "清理开机相关的临时文件和缓存",
                    "run_scan",
                    "startup_cache",
                    75,
                ),
            ],
            metrics: HashMap::from([
                ("启动项数量".to_string(), Value::from(5)),
                ("预计改进时间".to_string(), Value::from("10-15秒")),
            ]),
        },
        Some(AnalysisType::StorageLow) => SystemAnalysisResult {
            source: "rule".into(),
            analysis: "磁盘空间使用率较高，建议清理大文件和系统缓存以释放空间。".into(),
            suggestions: vec![
                s(
                    "清理大文件",
                    "扫描并清理超过1GB的大文件",
                    "navigate_to",
                    "largefiles",
                    90,
                ),
                s(
                    "清理系统缓存",
                    "清理系统临时文件和缓存",
                    "run_scan",
                    "system_cache",
                    80,
                ),
            ],
            metrics: HashMap::from([
                ("磁盘使用率".to_string(), Value::from("85%")),
                ("可释放空间".to_string(), Value::from("8.2GB")),
                ("大文件数量".to_string(), Value::from(3)),
            ]),
        },
        Some(AnalysisType::CleanupSafe) => SystemAnalysisResult {
            source: "rule".into(),
            analysis: "识别出可安全清理的缓存文件，清理后不会影响系统功能。".into(),
            suggestions: vec![
                s(
                    "清理浏览器缓存",
                    "清理Chrome、Safari等浏览器的缓存文件",
                    "navigate_to",
                    "browser_cache",
                    95,
                ),
                s(
                    "清理临时文件",
                    "清理系统临时文件和日志",
                    "run_scan",
                    "temp_files",
                    88,
                ),
            ],
            metrics: HashMap::from([
                ("可清理缓存".to_string(), Value::from("4.7GB")),
                ("安全级别".to_string(), Value::from("高")),
                ("影响评估".to_string(), Value::from("无负面影响")),
            ]),
        },
        Some(AnalysisType::PerformanceBottleneck) => SystemAnalysisResult {
            source: "rule".into(),
            analysis: "系统资源使用率较高，建议优化后台进程和内存使用。".into(),
            suggestions: vec![
                s(
                    "管理后台进程",
                    "查看并结束不必要的后台进程",
                    "navigate_to",
                    "process",
                    88,
                ),
                s(
                    "优化内存使用",
                    "清理内存缓存和优化应用设置",
                    "run_scan",
                    "memory_optimization",
                    82,
                ),
            ],
            metrics: HashMap::from([
                ("CPU使用率".to_string(), Value::from("78%")),
                ("内存使用率".to_string(), Value::from("82%")),
            ]),
        },
        _ => SystemAnalysisResult {
            source: "rule".into(),
            analysis: "系统运行状态良好，建议定期维护以保持最佳性能。".into(),
            suggestions: vec![s(
                "运行完整扫描",
                "执行完整的系统扫描获取详细报告",
                "run_scan",
                "full_system",
                70,
            )],
            metrics: HashMap::from([
                ("系统健康度".to_string(), Value::from("良好")),
                ("建议置信度".to_string(), Value::from("70%")),
            ]),
        },
    }
}

fn analysis_prompt(t: AnalysisType) -> &'static str {
    match t {
        AnalysisType::StorageLow => {
            "分析磁盘空间优化：\n1. 识别大文件和可清理项\n2. 建议存储优化策略\n3. 推荐重复文件清理\n4. 考虑备份和归档方案"
        }
        AnalysisType::CleanupSafe => {
            "分析安全清理项：\n1. 识别可安全删除的缓存\n2. 评估清理风险等级\n3. 建议清理优先级\n4. 确保重要数据不丢失"
        }
        AnalysisType::AppsUninstall => {
            "分析已安装应用：\n1. 识别不常用应用\n2. 评估应用价值和使用频率\n3. 建议卸载或保留\n4. 考虑替代方案"
        }
        AnalysisType::MemoryOptimize => {
            "分析内存使用优化：\n1. 识别内存泄漏和高占用进程\n2. 建议内存管理策略\n3. 推荐缓存优化方案\n4. 考虑虚拟内存设置"
        }
        AnalysisType::BatteryOptimize => {
            "分析电池优化：\n1. 识别耗电应用和设置\n2. 建议省电策略\n3. 推荐电源管理优化\n4. 平衡性能和续航"
        }
        AnalysisType::NetworkOptimize => {
            "分析网络优化：\n1. 识别网络连接问题\n2. 建议网络设置优化\n3. 推荐DNS和连接优化\n4. 考虑网络安全性"
        }
        AnalysisType::Privacy => {
            "分析隐私和安全：\n1. 识别隐私风险\n2. 建议安全设置优化\n3. 推荐数据保护策略\n4. 平衡便利性和安全性"
        }
        AnalysisType::Optimization => {
            "分析系统优化：\n1. 识别可优化设置\n2. 建议性能提升方案\n3. 推荐自动化维护\n4. 考虑用户体验影响"
        }
        AnalysisType::StartupSlow => {
            "分析启动项：\n1. 识别登录时自动启动的项\n2. 评估开机负担\n3. 建议禁用或保留\n4. 不输出命令或路径"
        }
        AnalysisType::PerformanceBottleneck => {
            "分析性能瓶颈：\n1. 识别高占用进程\n2. 评估资源竞争\n3. 建议优化方向\n4. 不给出结论性判断"
        }
    }
}

/// AI 失败时返回内置降级建议；成功时解析并做基本形状校验。
///
/// 结果里的 `source` 标明来源：`ai` 表示模型输出经过校验，`rule` 表示已回退到
/// 内置建议。调用方据此决定是否向用户展示「已降级」提示。
pub fn analyze_system(client: &AiClient, req: &SystemAnalysisContext) -> SystemAnalysisResult {
    let Some(t) = req.analysis_type else {
        return fallback_recommendations(None);
    };
    let prompt = format!("{}\n\n用户关注：{}", analysis_prompt(t), req.user_context);
    let Some(raw) = ask_text(
        client,
        "你是 CachePal 的系统分析助手。只输出 JSON：analysis（一句话分析）、suggestions（数组，字段 title/description/action/target/confidence）、metrics（对象）。",
        &prompt,
        true,
    ) else {
        return fallback_recommendations(Some(t));
    };
    let Ok(mut result) = serde_json::from_str::<SystemAnalysisResult>(&raw) else {
        return fallback_recommendations(Some(t));
    };
    result
        .suggestions
        .retain(|s| !s.title.is_empty() && (0..=100).contains(&s.confidence));
    if result.suggestions.is_empty() {
        return fallback_recommendations(Some(t));
    }
    result.source = "ai".into();
    result
}

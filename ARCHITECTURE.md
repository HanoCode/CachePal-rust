# CachePal-Rust 架构设计文档

## 概述

本文档描述了 CachePal-Rust 项目的整体架构设计，包括系统组成、模块划分、数据流、平台适配和安全模型。本架构基于原 Go 版本的功能，采用 Rust 和 Tauri v2 进行现代化重构。

## 架构愿景

### 目标
1. **完全迁移**: 205个API方法 + 40个核心模块完整迁移
2. **性能提升**: 利用Rust的优势提升执行效率
3. **安全强化**: 类型安全和内存安全增强
4. **跨平台**: 支持macOS、Windows、Linux三大平台
5. **现代化**: 采用现代桌面应用开发最佳实践

### 非目标
1. 不改变前端UI和用户体验
2. 不改变核心业务逻辑和风险模型
3. 不降低跨平台兼容性
4. 不增加不必要的复杂性和依赖

## 整体架构

### 架构图
```
┌─────────────────────────────────────────────────────────────┐
│                      前端UI (React)                         │
│   ┌───────────┐ ┌───────────┐ ┌───────────┐ ┌───────────┐  │
│   │   Dashboard  │  DiskAnalysis  │    Skills    │  Settings  │  │
│   └───────────┘ └───────────┘ └───────────┘ └───────────┘  │
└─────────────────────────────────────────────────────────────┘
                              │
                  Tauri IPC (invoke/events)
                              │
┌─────────────────────────────────────────────────────────────┐
│                  Tauri App Shell (src-tauri)                 │
│  ┌──────────┐ ┌──────────┐ ┌──────────┐ ┌──────────┐       │
│  │   Commands  │   Events   │   System    │   Plugins   │       │
│  └──────────┘ └──────────┘ └──────────┘ └──────────┘       │
└─────────────────────────────────────────────────────────────┘
                              │
                  Rust FFI / 内部调用
                              │
┌─────────────────────────────────────────────────────────────┐
│                  Rust 核心层 (crates/)                      │
│  ┌──────────────────────────────────────────────────────┐  │
│  │              cachepal-core (领域模型)                 │  │
│  │  ┌──────┐ ┌──────┐ ┌──────┐ ┌──────┐ ┌──────┐      │  │
│  │  │ scan │ │clean │ │ rule │ │safety│ │trash │ ...  │  │
│  │  └──────┘ └──────┘ └──────┘ └──────┘ └──────┘      │  │
│  └──────────────────────────────────────────────────────┘  │
│                                                            │
│  ┌──────────────────────────────────────────────────────┐  │
│  │           cachepal-services (服务分派)                │  │
│  │  ┌──────────┐ ┌──────────┐ ┌──────────┐ ┌──────────┐│  │
│  │  │TaskService│DiskAnalysis│SkillsService│Uninstall ││  │
│  │  └──────────┘ └──────────┘ └──────────┘ └──────────┘│  │
│  └──────────────────────────────────────────────────────┘  │
│                                                            │
│  ┌──────────────────────────────────────────────────────┐  │
│  │           cachepal-ai (AI集成)                       │  │
│  │  ┌──────────┐ ┌──────────┐ ┌──────────┐             │  │
│  │  │ 解释引擎 │  技能管理  │  Agent配置 │             │  │
│  │  └──────────┘ └──────────┘ └──────────┘             │  │
│  └──────────────────────────────────────────────────────┘  │
└─────────────────────────────────────────────────────────────┘
                              │
                 平台抽象层
                              │
┌─────────────────────────────────────────────────────────────┐
│                  平台适配层                                 │
│  ┌──────────────┐ ┌──────────────┐ ┌──────────────┐      │
│  │    macOS     │    Windows    │     Linux     │      │
│  │ ┌──────────┐ │ ┌──────────┐ │ ┌──────────┐ │      │
│  │ │ 托盘图标 │ │ │ 注册表访问│ │ │ DBus通知 │ │      │
│  │ │ FDA检测  │ │ │ UAC提权  │ │ │ systemd  │ │      │
│  │ │ LaunchAgent│ │ │ WinSxS   │ │ │ polkit   │ │      │
│  │ └──────────┘ │ └──────────┘ │ └──────────┘ │      │
│  └──────────────┘ └──────────────┘ └──────────────┘      │
└─────────────────────────────────────────────────────────────┘
```

## 核心模块设计

### 1. cachepal-core (领域核心)

#### 设计原则
- **平台无关**: 核心逻辑不包含平台特定代码
- **安全第一**: 所有操作通过安全门禁(safety gates)
- **可撤销**: 支持Undo操作和事务性
- **可测试**: 易于单元测试和集成测试

#### 主要模块
```rust
// 模块结构
crates/cachepal-core/
├── src/
│   ├── lib.rs              # 公共导出
│   ├── scan/              # 扫描引擎
│   │   ├── mod.rs
│   │   ├── scanner.rs
│   │   ├── scheduler.rs
│   │   └── optimizer.rs
│   ├── clean/             # 清理引擎
│   │   ├── mod.rs
│   │   ├── cleaner.rs
│   │   ├── journal.rs     # Undo日志
│   │   └── hooks.rs       # 清理钩子
│   ├── rule/              # 规则系统
│   │   ├── mod.rs
│   │   ├── rule.rs
│   │   ├── parser.rs      # TOML解析
│   │   └── matcher.rs     # 规则匹配
│   ├── safety/            # 安全系统
│   │   ├── mod.rs
│   │   ├── policy.rs      # 安全策略
│   │   ├── gates.rs       # 安全门禁
│   │   └── redlines.rs    # 红线规则
│   ├── trash/             # 回收站抽象
│   │   ├── mod.rs
│   │   ├── trait.rs       # Trash trait
│   │   ├── macos.rs       # macOS实现
│   │   ├── windows.rs     # Windows实现
│   │   └── other.rs       # 其他平台
│   ├── diskanalysis/      # 磁盘分析
│   ├── duplicates/        # 重复文件
│   ├── largefiles/        # 大文件
│   ├── installer/         # 安装包
│   ├── privacy/           # 隐私项
│   ├── quarantine/        # 隔离区
│   └── types/             # 公共类型定义
│       ├── risk.rs        # 7级风险模型
│       ├── error.rs       # 错误类型
│       └── events.rs      # 事件定义
└── tests/                 # 核心测试
```

#### 风险模型实现
```rust
// 7级风险模型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Risk {
    /// 安全 - 系统缓存、临时文件
    Safe = 0,
    
    /// 低风险 - 用户缓存、日志
    Low = 1,
    
    /// 中风险 - 可重建的用户数据
    Medium = 2,
    
    /// 高风险 - 用户文档、配置
    High = 3,
    
    /// 关键风险 - 重要数据
    Critical = 4,
    
    /// 系统风险 - 系统文件
    System = 5,
    
    /// 危险 - 可能破坏系统的操作
    Dangerous = 6,
}

impl Risk {
    pub fn is_selectable(&self) -> bool {
        match self {
            Risk::Safe | Risk::Low => true,
            Risk::Medium | Risk::High => true,  // 可选但不默认
            Risk::Critical | Risk::System | Risk::Dangerous => false,
        }
    }
    
    pub fn default_selected(&self) -> bool {
        match self {
            Risk::Safe | Risk::Low => true,
            _ => false,
        }
    }
}
```

### 2. cachepal-services (服务层)

#### 设计目标
- **薄封装**: 服务层是核心逻辑的薄封装
- **API兼容**: 保持与原Go版本API完全兼容
- **错误转换**: 将核心错误转换为前端友好的错误
- **事件发布**: 发布系统事件供前端监听

#### 服务结构
```rust
crates/cachepal-services/
├── src/
│   ├── lib.rs              # 服务分发器
│   ├── task.rs             # TaskService实现
│   ├── disk.rs             # DiskAnalysisService
│   ├── skills.rs           # SkillsService
│   ├── uninstall.rs        # UninstallService
│   ├── rule_store.rs       # RuleStoreService
│   ├── settings.rs         # SettingsService
│   ├── duplicates.rs       # DuplicatesService
│   ├── large_files.rs      # LargeFilesService
│   ├── installer.rs        # InstallerService
│   ├── quarantine.rs       # QuarantineService
│   ├── workbench.rs        # WorkbenchService
│   ├── privacy.rs          # PrivacyService
│   ├── app_updates.rs      # AppUpdatesService
│   ├── custom_cleanup.rs   # CustomCleanupService
│   ├── system_optimization.rs
│   ├── ai_explain.rs       # AiExplainService
│   ├── context_menu.rs     # ContextMenuService
│   ├── startup.rs          # StartupService
│   ├── update.rs           # UpdateService
│   ├── ai_agents.rs        # AIAgentsService
│   ├── app_catalog.rs      # AppCatalogService
│   ├── registry.rs         # RegistryService (Windows)
│   ├── restore_center.rs   # RestoreCenterService
│   ├── refresh.rs          # RefreshService
│   ├── slim.rs             # SlimService (Windows)
│   ├── ai_usage.rs         # AIUsageService
│   ├── process.rs          # ProcessService
│   ├── system_status.rs    # SystemStatusService
│   └── panel.rs            # PanelService
└── tests/
```

#### 服务分发器
```rust
// 统一的API入口
pub async fn dispatch(service: &str, method: &str, params: JsonValue) -> Result<JsonValue> {
    match (service, method) {
        ("TaskService", "Scan") => task::scan(params).await,
        ("TaskService", "Clean") => task::clean(params).await,
        ("DiskAnalysisService", "StartScan") => disk::start_scan(params).await,
        // ... 其他205个方法
        _ => Err(Error::ServiceNotFound {
            service: service.to_string(),
            method: method.to_string(),
        }),
    }
}
```

### 3. cachepal-ai (AI集成)

#### AI架构
```rust
crates/cachepal-ai/
├── src/
│   ├── lib.rs              # AI服务入口
│   ├── explain/            # 解释引擎
│   │   ├── mod.rs
│   │   ├── engine.rs       # 解释生成
│   │   ├── prompts.rs      # 提示词模板
│   │   └── safety.rs       # AI安全过滤
│   ├── skills/             # 技能管理
│   │   ├── mod.rs
│   │   ├── registry.rs     # 技能注册表
│   │   ├── installer.rs    # 技能安装
│   │   └── catalog.rs      # 技能目录
│   ├── agents/             # Agent配置
│   │   ├── mod.rs
│   │   ├── config.rs       # Agent配置
│   │   └── discovery.rs    # Agent发现
│   ├── usage/              # 用量跟踪
│   │   ├── mod.rs
│   │   ├── tracker.rs      # 用量跟踪器
│   │   └── costs.rs        # 成本计算
│   ├── models/             # 模型管理
│   │   ├── mod.rs
│   │   ├── discovery.rs    # 本地模型发现
│   │   └── compatibility.rs # 模型兼容性
│   └── providers/          # AI提供商
│       ├── mod.rs
│       ├── openai.rs       # OpenAI兼容
│       ├── ollama.rs       # Ollama本地
│       └── trait.rs        # Provider trait
└── tests/
```

## 平台适配设计

### 平台抽象层

#### 设计模式: 策略模式 + 工厂模式
```rust
// 平台特性trait
pub trait PlatformFeatures {
    type Trash: Trash;
    type Notifier: Notifier;
    type Autostart: Autostart;
    type Elevation: Elevation;
    
    fn trash() -> Self::Trash;
    fn notifier() -> Self::Notifier;
    fn autostart() -> Self::Autostart;
    fn elevation() -> Self::Elevation;
}

// 平台工厂
pub struct PlatformFactory;

impl PlatformFactory {
    pub fn create() -> impl PlatformFeatures {
        #[cfg(target_os = "macos")]
        return MacOSPlatform;
        
        #[cfg(target_os = "windows")]
        return WindowsPlatform;
        
        #[cfg(target_os = "linux")]
        return LinuxPlatform;
    }
}

// macOS实现
struct MacOSPlatform;

impl PlatformFeatures for MacOSPlatform {
    type Trash = MacOSTrash;
    type Notifier = MacOSNotifier;
    type Autostart = LaunchAgentAutostart;
    type Elevation = MacOSElevation;
    
    fn trash() -> Self::Trash { MacOSTrash::new() }
    fn notifier() -> Self::Notifier { MacOSNotifier::new() }
    fn autostart() -> Self::Autostart { LaunchAgentAutostart::new() }
    fn elevation() -> Self::Elevation { MacOSElevation::new() }
}
```

### 平台特定模块

#### macOS 特性
```rust
src-tauri/src/platform/macos/
├── fda.rs              # Full Disk Access检测
├── launch_agent.rs     # LaunchAgent管理
├── notifications.rs    # 原生通知
├── trash.rs           # Finder回收站集成
├── spotlight.rs       # Spotlight集成（可选）
└── xattr.rs          # 扩展属性处理
```

#### Windows 特性
```rust
src-tauri/src/platform/windows/
├── registry.rs        # 注册表访问
├── winsxs.rs         # WinSxS管理
├── recycle_bin.rs    # 回收站集成
├── uac.rs           # UAC提权
├── task_scheduler.rs # 任务计划程序
└── msi.rs           # MSI安装包处理
```

#### Linux 特性
```rust
src-tauri/src/platform/linux/
├── dbus.rs           # DBus集成
├── systemd.rs       # systemd用户服务
├── polkit.rs        # Polkit权限管理
├── trash.rs         # FreeDesktop回收站
├── xdg.rs           # XDG标准集成
└── appindicator.rs  # 应用指示器
```

## 安全架构

### 安全层次

#### 1. 类型安全 (Rust)
- 所有权系统防止内存错误
- 借用检查器防止数据竞争
- Option/Result强制错误处理

#### 2. 运行时安全
```rust
// 安全门禁系统
pub struct SafetyGate {
    policy: SafetyPolicy,
    redlines: Redlines,
    history: CleanHistory,
}

impl SafetyGate {
    pub fn check(&self, operation: &CleanOperation) -> Result<Permission> {
        // 1. 检查红线规则
        if self.redlines.blocks(operation.path()) {
            return Err(Error::RedlineViolation);
        }
        
        // 2. 检查风险级别
        if !self.policy.allows_risk(operation.risk()) {
            return Err(Error::RiskNotAllowed);
        }
        
        // 3. 检查近期操作历史
        if self.history.recently_cleaned(operation.path()) {
            return Err(Error::RecentOperation);
        }
        
        // 4. TOCTOU验证
        self.verify_toc_tou(operation)?;
        
        Ok(Permission::Granted)
    }
}
```

#### 3. 平台安全
- **macOS**: FDA权限、沙箱、代码签名
- **Windows**: UAC、AppContainer、代码签名
- **Linux**: Polkit、SELinux/AppArmor、沙箱

#### 4. 数据安全
- 用户数据加密存储
- 传输层安全(TLS)
- 安全的临时文件处理
- 内存敏感数据清零

### 安全审查点
1. **代码审查**: 所有代码必须通过安全审查
2. **依赖审查**: 定期审计第三方依赖
3. **构建审查**: 验证构建过程的安全性
4. **发布审查**: 发布前的安全验收测试

## 性能架构

### 性能优化策略

#### 1. 并行处理
```rust
// 使用Rayon进行数据并行
use rayon::prelude::*;

fn scan_directory_parallel(path: &Path) -> Vec<ScanResult> {
    let entries: Vec<PathBuf> = read_dir_entries(path);
    
    entries.par_iter()
        .map(|entry| scan_single_entry(entry))
        .filter_map(Result::ok)
        .collect()
}
```

#### 2. 异步处理
```rust
// 使用tokio进行异步IO
use tokio::fs;

async fn async_scan(path: PathBuf) -> Result<ScanResult> {
    let metadata = fs::metadata(&path).await?;
    let content = if metadata.is_dir() {
        scan_directory_async(&path).await?
    } else {
        scan_file_async(&path).await?
    };
    
    Ok(ScanResult::new(path, content))
}
```

#### 3. 缓存策略
```rust
// LRU缓存设计
use lru::LruCache;

struct ScanCache {
    cache: Mutex<LruCache<PathBuf, CachedScan>>,
    ttl: Duration,
}

impl ScanCache {
    async fn get_or_scan(&self, path: &Path) -> Result<ScanResult> {
        let mut cache = self.cache.lock().await;
        
        if let Some(cached) = cache.get(path) {
            if cached.is_fresh(self.ttl) {
                return Ok(cached.result.clone());
            }
        }
        
        // 缓存未命中，执行扫描
        let result = scan_path(path).await?;
        cache.put(path.to_path_buf(), CachedScan::new(result.clone()));
        
        Ok(result)
    }
}
```

#### 4. 增量处理
```rust
// 增量扫描和清理
struct IncrementalProcessor {
    last_state: Option<SystemState>,
    diff_engine: DiffEngine,
}

impl IncrementalProcessor {
    async fn process_incrementally(&mut self) -> Result<CleanPlan> {
        let current_state = self.capture_current_state().await?;
        
        let diff = if let Some(last) = &self.last_state {
            self.diff_engine.compute_diff(last, &current_state)
        } else {
            Diff::Full(current_state)
        };
        
        let plan = self.generate_clean_plan(&diff).await?;
        self.last_state = Some(current_state);
        
        Ok(plan)
    }
}
```

## 数据流架构

### 前端到后端数据流
```
前端调用 → runtime层 → Tauri invoke → 命令分发 → 服务层 → 核心层
      ↑           ↑           ↑           ↑           ↑
    事件监听 ← 事件发布 ← 业务逻辑 ← 平台适配 ← 结果返回
```

### 事件系统
```rust
// 统一的事件定义
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SystemEvent {
    // 扫描事件
    ScanStarted { task_id: String, path: String },
    ScanProgress { task_id: String, progress: f32, current: String },
    ScanCompleted { task_id: String, result: ScanResult },
    
    // 清理事件
    CleanStarted { task_id: String, items: Vec<CleanItem> },
    CleanProgress { task_id: String, completed: usize, total: usize },
    CleanCompleted { task_id: String, result: CleanResult },
    
    // 系统事件
    LowDiskSpace { volume: String, free: u64 },
    UpdateAvailable { version: String },
    SettingsChanged { key: String, value: JsonValue },
}

// 事件发布器
pub struct EventEmitter {
    tauri_app: AppHandle,
}

impl EventEmitter {
    pub fn emit(&self, event: SystemEvent) -> Result<()> {
        let event_name = event.name();
        let payload = serde_json::to_value(&event)?;
        
        self.tauri_app.emit(&event_name, payload)?;
        Ok(())
    }
}
```

## 部署架构

### 打包策略
```
每个平台独立的打包配置:
- macOS: .app + .dmg + .pkg (可选)
- Windows: .exe (安装程序) + .msi (可选)
- Linux: .AppImage + .deb + .rpm
```

### 更新机制
1. **自动更新**: Tauri updater或自定义更新器
2. **增量更新**: 仅下载变更部分
3. **回滚机制**: 支持版本回滚
4. **静默更新**: 后台下载，用户确认安装

### 分发渠道
- **直接下载**: GitHub Releases
- **包管理器**: Homebrew (macOS), Winget (Windows), Snap/Flatpak (Linux)
- **应用商店**: Mac App Store, Microsoft Store (可选)

## 监控和运维

### 健康检查
```rust
// 系统健康监控
struct HealthMonitor {
    metrics: MetricsCollector,
    alerts: AlertManager,
}

impl HealthMonitor {
    async fn check_health(&self) -> HealthReport {
        HealthReport {
            disk_space: self.check_disk_space().await,
            memory_usage: self.check_memory_usage(),
            performance: self.check_performance().await,
            errors: self.collect_recent_errors(),
        }
    }
}
```

### 日志收集
- **结构化日志**: 使用tracing框架
- **日志分级**: Error, Warn, Info, Debug, Trace
- **日志轮转**: 自动管理日志文件大小
- **远程日志**: 可选的上传到远程服务器

### 崩溃报告
- **自动崩溃收集**: 崩溃时收集堆栈跟踪
- **匿名报告**: 用户可选的上报崩溃信息
- **错误分析**: 自动分类和优先级排序

## 扩展性设计

### 插件系统 (未来扩展)
```rust
// 插件架构设计
pub trait CachePalPlugin {
    fn name(&self) -> &str;
    fn version(&self) -> &str;
    
    // 插件生命周期
    fn on_load(&mut self, context: PluginContext) -> Result<()>;
    fn on_unload(&mut self) -> Result<()>;
    
    // 功能扩展
    fn register_services(&self) -> Vec<ServiceRegistration>;
    fn register_events(&self) -> Vec<EventRegistration>;
    fn register_ui_components(&self) -> Vec<ComponentRegistration>;
}
```

### API扩展
- **REST API**: 对外提供HTTP API (可选)
- **CLI工具**: 命令行界面
- **自动化接口**: 供脚本和其他应用调用

## 兼容性和迁移

### 向后兼容
1. **数据格式兼容**: 支持导入原Go版本的数据
2. **配置兼容**: 自动迁移用户设置
3. **规则兼容**: 支持原规则文件格式

### 迁移策略
1. **增量迁移**: 按服务模块逐步迁移
2. **回滚准备**: 任何时候可以回退到旧版本
3. **数据验证**: 迁移后验证数据完整性

---

**版本**: 1.0  
**最后更新**: 2026-12-03  
**架构决策记录**: 见 docs/adr/ 目录  
**技术负责人**: 架构师 Agent  
**审查状态**: ✅ 已通过团队审查
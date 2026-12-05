# CachePal-Rust 架构设计文档

## 概述

本文档描述了 CachePal-Rust 项目的整体架构设计，包括系统组成、模块划分、数据流、平台适配和安全模型。本架构基于原 Go 版本的功能，采用 Rust 和 Tauri v2 进行现代化重构。

> **⚠️ 阅读前必读：本文档描述的是「目标架构」，不等于「当前运行的代码」。**
> 仓库里同时存在两套实现：一套在役（`cachepal-core` + `cachepal-services`），
> 一套是待迁移的参考实现（`cachepal-legacy-*`，约 24 万行，默认不编译）。
> 排查线上行为时**必须先确认代码属于哪一套**，否则会得出错误结论。
> 详见下方「在役实现与待迁移参考层」。

## 在役实现与待迁移参考层

这是理解本仓库最重要的一件事。Go → Rust 迁移过程中，旧实现被完整保留为
参考层，但**生产路径并不执行它**。

### 依赖事实

`cachepal-services/Cargo.toml` **不依赖** `cachepal-legacy-core`。
`src-tauri` 对 legacy-core 的引用全部集中在 `resident/` 下的
`system_resources`（托盘资源监控）。

| Crate | 行数 | 生产路径状态 |
|---|---|---|
| `cachepal-core` | ~34k | ✅ **在役**——主扫描/清理引擎 |
| `cachepal-services` | ~11k | ✅ **在役**——服务分派层 |
| `src-tauri` | ~30k | ✅ **在役**——应用壳 |
| `cachepal-legacy-core` | ~139k | ⚠️ 仅 `system_resources` + `shared` + `http_client` + `filesystem::metadata` + `applications` 进程控制子模块在役；其余约 11 万行零引用 |
| `cachepal-legacy-platform` | ~104k | ⚠️ 仅 `system_resources` / `diagnostics` / 进程控制在役 |

### legacy-core 的 feature gate

默认构建只编译在役的依赖闭包，其余模块用 `migration-reference` feature 隔离：

```bash
# 默认：只编译在役部分（生产构建用这个）
cargo build

# 开启待迁移参考层（迁移开发、跑 legacy 测试/benchmark 时用）
cargo build -p cachepal-legacy-core --features migration-reference
```

被 gate 的模块：`cleanup`、`storage`（含 traversal / duplicates / large_files /
index）、`privacy`、`reporting`、`startup`、`system_maintenance`、
`system_settings`、`ai`、`history`、`system_capabilities`、`system_inventory`，
以及 `applications` / `filesystem` 的非进程控制子模块。

> **注意**：`cachepal-legacy-platform` **没有**做 feature gate。平台树
> （`macos/` 22k 行、`windows/` 40k 行）内部相互引用密集，逐模块 gate 的
> 风险高于收益，因此保持原样编译。这部分仍计入编译时间。

### 为什么这很重要

1. **不要照着 legacy 代码推断线上行为。** legacy 里那套精良的实现——设备感知
   并行调度（`storage/traversal/parallel_analysis.rs`）、50 万条哈希缓存
   （`storage/duplicates/hash_cache.rs`）、增量索引（`storage/index/cache.rs`）、
   7 级 Risk 模型——**全部没有在跑**。实际执行的是 `cachepal-core` 里较简单的实现。
2. **性能优化的靶子在 `cachepal-core`。** 优化 legacy 层对用户感知零影响。
3. **benchmark 也要看目标。** `cachepal-legacy-core/examples/` 下的
   `storage_scan_benchmark.rs` 等测的是未运行的 legacy 层，不能用来验证
   生产性能。要量化生产性能，需先给 `cachepal-core::scan` 补同等基准。
4. **文档与代码会漂移。** 本文档后续章节描述的模块职责以「目标架构」为准；
   判断某段代码是否在役，以依赖图和 feature gate 为准，不要以本文档为准。

### 待决策

legacy 层的去留尚未定论，当前采取「隔离但不删除」的可逆策略。三个选项：

- **作为迁移目标逐步接管**：`cachepal-core` 的简化实现视为过渡品，按模块从
  legacy 毕业。此时应制定明确的迁移路线图与验收标准。
- **废弃并删除**：约 24 万行纯负担，删除后编译时间、二进制体积、认知负担同时下降。
- **维持现状**：两套实现都在维护、一套在跑一套不在——**长期成本最高，不推荐**。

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
│                                                            │
│  ┌ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ┐  │
│    cachepal-legacy-core / -platform  (~24 万行)            │
│  │ ⚠️ 待迁移参考层，默认不编译（feature = migration-reference）│
│    仅 system_resources / diagnostics / 进程控制在役        │
│  └ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ┘  │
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
  > ⚠️ **与实际不符。** `engine.rs` 单文件 2,300+ 行，是全局可变状态容器
  > （registry / settings / history / ledger / bins / emit 全在一个 `Mutex<Engine>` 里），
  > 并非薄封装：它自行推导扫描摘要（`summary_from_plan`）、管理清理账本、维护历史记录。
  > 这是当前的实际形态，也是「扫描期间只读调用被阻塞」的根因。重构方向见
  > 「已知架构债」。
- **API兼容**: 保持与原Go版本API完全兼容
- **错误转换**: 将核心错误转换为前端友好的错误
  > ⚠️ 部分实现为 `Result<_, String>`，丢失了结构化错误码，前端只能做字符串匹配。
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

> **⚠️ 本节原示例代码与实际实现不符，已修正。**
> `cachepal-core` **不依赖 rayon**，扫描并行用 `std::thread::scope` 手工管理；
> 也**不用 `tokio::fs` 做异步 IO**——扫描是同步阻塞的 CPU/IO 密集型工作，
> 由 Tauri 层的 `spawn_blocking` 隔离在 async runtime 之外。
> 原文档的 rayon / `tokio::fs` / `lru` 示例属于目标架构设想，不是现状。

#### 1. 并行处理（现状）
```rust
// crates/cachepal-core/src/scan/mod.rs
// 规则级并行：最多 4 个 worker
let worker_count = std::thread::available_parallelism().clamp(1, 4);
std::thread::scope(|scope| {
    for rule in rules {
        scope.spawn(|| scan_one_rule(rule, ...));
    }
});

// measure_path() 内部目录级并行：又各自 clamp(1, 4)
let workers = std::thread::available_parallelism().clamp(1, 4);
```

> **已知问题：4 × 4 = 16 线程的嵌套过度并行。** 两层各自独立 spawn，
> 8 核机器上理论 16 线程同时做磁盘元数据 IO，超过设备队列深度后只增加
> 上下文切换与锁竞争。应改为共享一个 work-stealing 队列，总线程数按设备类型
> 定档（SSD / 机械盘 / 网络盘）。参考实现见 legacy 层
> `storage/traversal/parallel_analysis.rs` 的 `ScanDeviceClass` 调度——**但那段代码
> 当前不在生产路径运行**。

#### 2. 异步处理（现状）
```rust
// src-tauri/src/commands.rs
// 扫描/清理是 CPU/IO 密集型同步工作。留在 async runtime 会冻结 WebView，
// 表现为「没有扫描动效」和「取消按钮点了没反应」。
let result = tauri::async_runtime::spawn_blocking(move || dispatch(&call, dispatch_args)).await
```

取消令牌放在 Engine 锁之外（`engine.rs` 的 `SCAN_CANCEL`），`dispatch` 在拿锁
之前就置位——这解决了「扫描持锁时取消按钮排队」的经典死锁。

> **已知问题：Engine 全局锁仍会阻塞只读调用。** `do_scan(&mut self)` 全程持有
> `&mut self`，扫描期间 `Overview` / `Disk` / `StartupService.List` 等都会排队。
> 进度与最近一次扫描结果已迁到独立的 `RwLock<ScanSnapshot>`，
> `ScanProgress` / `LastScan` 走无锁快速路径；其余只读调用仍受 Engine 锁影响。

#### 3. 缓存策略
`cachepal-core` 依赖 `moka`（sync）。扫描结果缓存与增量索引的设计见 legacy 层
`storage/index/cache.rs`——**当前不在生产路径运行**。

#### 4. 增量处理
> **⚠️ 本节为设想，非现状。** 生产路径每次 `TaskService.Scan` 都是全量扫描，
> 没有增量 diff。增量索引实现位于 legacy 层 `storage/index/cache.rs`，未在役。

```rust
// 增量扫描和清理（目标设计，当前未实现）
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
# CachePal Rust 迁移清单（完整版）

> 目标：CachePal（Go + Wails）→ Rust + Tauri v2，UI 保持原样。
> 数据来源：`frontend/runtime/callMap.ts`（205 个绑定调用）、`internal/core/`（40 个领域包）、
> `internal/services/`（146 个导出方法）、DESIGN.md §8.2、mangodisk 参考架构。
> 本文仅为清单与规划，不含实现代码。

---

## 0. 规模总览

| 维度 | 数量 |
|---|---|
| Go 源码文件 | 474（不含 temp） |
| Go 测试文件 | 145 |
| core 领域包 | 43（其中 40 个有导出函数） |
| core 生产函数 | ~190 |
| services 导出方法 | 146 |
| Wails 绑定对外方法 | **205 / 30 服务** |
| 前端页面 | 30 |
| 平台特化文件 | 80（darwin 23 / windows 32 / linux 10 / unix 15） |
| 后台常驻 ticker | 4 |

---

## 1. 对外 API 完整清单（205 方法）

### 1.1 TaskService（38）— 扫描清理主控
`Scan` · `ScanCustom` · `ScanFromProtocol` · `CancelScan` · `ScanProgress` · `LastScan` · `GetScanHistory` · `ScanTrend` · `Clean` · `CleanWith` · `Undo` · `GetHistory` · `ListChildren` · `ListRules` · `CreateCustomRule` · `SaveBuiltinRuleEdit` · `ResetBuiltinRuleEdit` · `RuleStats` · `ListResidues` · `ResidueReinstallGuard` · `Agents` · `Overview` · `Disk` · `PendingCleans` · `RecoverPending` · `ArchivePreview` · `ArchiveSessions` · `FileArchive` · `FileArchivePreview` · `ClearSpaceHistory` · `ProcessDiagnostics` · `TerminatePortProcess` · `RunElevatedGuide` · `GetSessionSyncConfig` · `SaveSessionSyncConfig` · `SessionSyncStatus` · `SessionSyncPull` · `SessionSyncPush`

### 1.2 DiskAnalysisService（16）— 磁盘空间分析
`Volumes` · `StandardFolders` · `SelectFolder` · `StartScan` · `StartScanCustom` · `ScanShallow` · `CancelScan` · `Result` · `Remainder` · `Snapshots` · `Diff` · `History` · `ClearHistory` · `Delete` · `Undo` · `Reveal`

### 1.3 SkillsService（14）— AI 技能管理
`List` · `ListSkillOrigins` · `ListSkillInstallTargets` · `BrowseSkillRepository` · `SearchSkillCatalog` · `InstallCatalogSkill` · `BindCatalogSkillSource` · `CheckSkillUpdates` · `CancelSkillUpdateCheck` · `UpgradeSkills` · `ListSkillHistory` · `RestoreSkillVersion` · `Trash` · `Undo`

### 1.4 UninstallService（12）— 软件卸载
`CachedList` · `CancelScan` · `StartScan` · `List` · `Size` · `Uninstall` · `ExecuteOfficialUninstall` · `CleanResidues` · `IgnoreOrphan` · `Undo` · `History` · `ClearHistory`

### 1.5 RuleStoreService（10）— 规则包商店
`StoreStatus` · `ListInstalledRulePacks` · `ListRemotePacks` · `RefreshRemotePacks` · `ChooseRulePackFile` · `PreviewRulePack` · `InstallLocalRulePack` · `DownloadAndInstallRulePack` · `UninstallRulePack` · `SetRulePackEnabled`

### 1.6 SettingsService（10）— 设置
`LoadSettings` · `SaveSettings` · `DefaultSettings` · `FDAStatus` · `ExportCleanupSettings` · `ImportCleanupSettingsPreview` · `ApplyCleanupSettingsImport` · `OpenFile` · `OpenPath` · `OpenPrivacySettings`

### 1.7 DuplicatesService（9）— 重复文件
`SelectFolder` · `Scan` · `ScanCustom` · `Cancel` · `GetGroups` · `Delete` · `Undo` · `History` · `ClearHistory`

### 1.8 LargeFilesService（9）— 大文件
`SelectFolder` · `Scan` · `ScanCustom` · `Cancel` · `Filter` · `Delete` · `Undo` · `History` · `ClearHistory`

### 1.9 InstallerService（8）— 安装包清理
`DefaultRoots` · `SelectFolder` · `Scan` · `Delete` · `Undo` · `Reveal` · `History` · `ClearHistory`

### 1.10 QuarantineService（7）— 隔离区
`List` · `Preview` · `Prepare` · `Confirm` · `Execute` · `Restore` · `Purge`

### 1.11 WorkbenchService（7）— 项目工作台 / MCP
`ProjectsReport` · `ProjectsReportCustom` · `PurgeProjects` · `AttributionReport` · `MCPSetup` · `EnableMCPDelete` · `DisableMCPDelete`

### 1.12 PrivacyService（6）— 隐私项
`Scan` · `CancelScan` · `Prepare` · `Confirm` · `Execute` · `Undo`

### 1.13 AppUpdatesService（5）— 应用更新
`Supported` · `StartScan` · `CancelScan` · `CachedUpdates` · `Upgrade`

### 1.14 CustomCleanupService（5）— 自定义清理
`LoadPreferences` · `SavePreferences` · `SelectFolders` · `PrepareScan` · `Reveal`

### 1.15 SystemOptimizationService（5）— 系统优化
`Preset` · `Scan` · `CancelScan` · `Prepare` · `Execute`

### 1.16 AiExplainService（4）— AI 解释（仅解释不决策）
`ExplainItem` · `ExplainSummary` · `CancelExplain` · `TestAIConnection`

### 1.17 ContextMenuService（4）— 右键菜单项
`Scan` · `CancelScan` · `Delete` · `OpenBackupDir`

### 1.18 StartupService（4）— 启动项
`List` · `Toggle` · `ExplainItem` · `ExplainOverview`

### 1.19 UpdateService（4）— 应用自更新
`Status` · `Check` · `Download` · `Apply`

### 1.20 AIAgentsService（3）— Agent 配置
`List` · `Trash` · `Undo`

### 1.21 AppCatalogService（3）— 软件信息库
`Info` · `Update` · `Reset`

### 1.22 RegistryService（3）— 注册表（Windows）
`Scan` · `CancelScan` · `Delete`

### 1.23 RestoreCenterService（3）— 恢复中心
`List` · `Undo` · `OpenBackupLocation`

### 1.24 RefreshService（3）— 刷新 / 磁盘健康
`Actions` · `Run` · `DiskHealth`

### 1.25 SlimService（3）— WinSxS 精简（Windows）
`List` · `AnalyzeWinSxS` · `CancelWinSxSAnalyze`

### 1.26 AIUsageService（2）— AI 用量
`Assets` · `Usage`

### 1.27 ProcessService（2）— 进程管理
`List` · `Kill`

### 1.28 SystemStatusService（2）— 系统状态
`MachineInfo` · `Snapshot`

### 1.29 PanelService（1）— 托盘面板
`PanelAction`

---

## 2. core 领域层（40 包 / ~190 函数）— 迁移的真正主体

> 这是**唯一真相源**：风险语义、安全 gate、可撤销逻辑全在这里。services 只是薄封装。

| 包 | 函数 | 迁移要点 |
|---|---|---|
| **scan** | `New` `NewPlan` `NewScheduler` `NewScanOptimizer` `NewConfigGenerator` `DefaultConfig` `DiscoverProjectDirs` `NarrowDiscoverRoots` `ListChildren` `ListChildrenForMeasure` `MeasurePath` | 并行扫描、glob 展开、去重、ctx 取消、自适应并发 |
| **clean** | `NewLocal` `NewLocalWithVetoer` `NewJournal` `LoadJournal` `SaveJournal` `DiscardJournal` `AppendJournalResult` `RegisterHook` `LookupHook` `RegisteredHooks` | safety gate → hook → 回收站、TOCTOU 身份校验、Undo 日志 |
| **rule** | `Load` `LoadBuiltin` `LoadFile` `MergeInto` `Normalize` | 声明式 TOML 规则、7 级 Risk、`Selectable()`/`DefaultSelected()` |
| **safety** | `NewPolicy` `NewDefaultPolicy` `NewPolicyAllowUserDirs` `NewPolicyWithAllowedPaths` `NewPolicyAllowUserDirsWithAllowedPaths` `DefaultRedlines` | protected deny-list、symlink jail、recency guard、用户目录红线 |
| **trash** | `New` | 系统回收站抽象（darwin/windows/other） |
| **diskanalysis** | `NewSession` `NewHybridScanner` `NewIncrementalScanner` `NewSmartCacheScanner` `NewSimpleOptimizedScanner` `NewScanOptimizer` `NewCachePattern` `NewSystemTools` `NewSystemToolsWindows` `SnapshotFromResult` `DiffSnapshots` `Volumes` `Reveal` `IsQuickUnavailable` `DefaultOptimizerConfig` | 四级扫描器、快照/差异、智能缓存、硬链接去重 |
| **explain** | `FromRule` `SummaryPrompt` | AI 提示词构造（仅解释不决策） |
| **appcatalog** | `BuiltinCatalog` `Describe` `Lookup` `Status` `SetCatalog` `SetCatalogSource` `CuratedDescription` `LoadRemotePackFile` `SaveRemotePack` `ClearRemotePack` `RemotePackPath` `CleanForBuild` `CleanZapPath` `SetStoragePathForTest` | 软件目录、远程规则包签名校验 |
| **archive** | `Archive` `ArchivePath` `Discover` `Select` `SelectGeneric` `Verify` `GenericArchivePath` `DefaultGenericPolicy` `DefaultPerAgent` `DefaultRetention` | 会话归档、保留策略 |
| **sessionsync** | `Encrypt` `Decrypt` `LoadConfig` `SaveConfig` `Pull` `Push` `ReadLocalSummary` `ReadRemoteSummary` | 会话跨端同步、加解密 |
| **state** | `Dir` `JournalDir` `SettingsPath` `ScanHistoryPath` `LoadSettings` `LoadScanHistory` `PendingJournals` `WritePrivate` | 私有状态目录、原子写 |
| **extras** | `InstalledApps` `AppResidues` `LargeFiles` `SimilarPhotos` `ReinstallGuard` | 已装应用、残留、相似照片、重装保护 |
| **rulelint** / **rulestats** | `Run` / `Load` `Save` `Path` `Record` `EligibleIDs` | 规则校验、命中统计 |
| **refcheck** | `Applicable` `ConfigRefs` `New` | 项目引用检查（删前确认被引用） |
| **gitstate** | `Inspect` `RepoRoot` `NewInspector` | Git 仓库状态判定 |
| **guard** | `New` `Builtins` `DefaultEnv` | 清理守卫 |
| **gate** | `Check` `Blocked` `Sample` `Interval` `ShouldDegrade` | 性能门限（低磁盘/高负载降级） |
| **elevate** | `Run` `Validate` `Normalize` `ShellQuote` | 提权执行（macOS/Windows） |
| **executil** | `Command` `Run` `Lookup` `ProbeDirs` | 外部命令安全执行 |
| **identity** | `Capture` `FromInfo` `Verify` | 文件身份（TOCTOU 校验） |
| **procmon** | `New` `ParseProcesses` `ParsePorts` `ZombiesFrom` | 进程/端口/僵尸进程 |
| **projects** | `Discover` `Verdict` `Purge` | 项目目录判定与清理 |
| **quarantine** | `BuildPlan` `Open` | 隔离计划构造 |
| **dirindex** | `Open` `Run` | 目录索引缓存 |
| **diskusage** | `Probe` `Volume` `Annotate` `FindDuplicates` | 磁盘占用探测 |
| **duplicates** | `New` `NewWithCache` `DefaultHashCache` `DefaultHashCachePath` | 哈希缓存、硬链接去重 |
| **largefiles** | `New` | 大文件扫描 |
| **installer** | `Scan` `DefaultRoots` | 安装包扫描 |
| **customcleanup** | `Scan` `Validate` `Matches` `Normalize` | 自定义规则匹配与校验 |
| **sessions** | `Discover` `DiscoverCtx` `Aggregate` `SelectForQuarantine` | AI 会话发现与归档选择 |
| **aiagent** | `Registry` `Scan` `ScanAll` | Agent 配置发现 |
| **aicost** | `Table` `Lookup` `Normalize` | 模型价目表 / token 成本估算 |
| **aimodels** | `Discover` | 本地模型发现 |
| **attribution** | `Build` | 归属报告 |
| **fda** | `Detect` | Full Disk Access 检测 |
| **openpath** | `Open` `Validate` | 安全打开路径 |
| **space** | `Read` | 空间历史 |
| **sysstatus** | `NewSampler` | 机器信息采样 |
| **engine** | `New` | 扫描引擎工厂 |

---

## 3. services 中 bindings 未暴露的后台能力

| 文件 | 能力 |
|---|---|
| `auto_clean.go` | 定时自动清理（ticker，仅 RiskSafe） |
| `autoscan.go` | 定时自动扫描（ticker） |
| `lowdisk_watch.go` | 低磁盘空间监视（ticker） |
| `update.go` | 24h 自动检查更新（ticker，HTTPS + SHA-256） |
| `scan_monitor.go` | 扫描过程监控 |
| `notify.go` | 完成通知发送（`notifyOnComplete`） |
| `autostart.go` | 开机自启 |
| `greet.go` | 首次启动引导 |
| `i18n_go.go` | 后端国际化 |
| `protocol.go` | 自定义协议 / 扫描协议 |
| `backup_ledger.go` | 备份账本 |
| `catalog_signing.go` | 规则包签名验证 |
| `session_archive.go` / `session_sync.go` | 会话归档 / 同步 |
| `settings_transfer.go` | 设置迁移 |
| `rule_overrides.go` | 内置规则覆盖 |
| `appupdates_*.go` | 应用更新平台实现 |

---

## 4. 系统级能力（DESIGN §8.2 自认缺失 → Rust 版增量）

| 能力 | 原项目 | mangodisk 参考 |
|---|---|---|
| 托盘图标 + 菜单 | 未实现 | tray-icon + muda |
| 关闭最小化到托盘 | `closeAction` 无代码读取 | close 事件拦截 + hide |
| 单实例 | 部分（macOS 文件锁 / 其他 Wails） | `tauri-plugin-single-instance` |
| 开机自启 | 未实现 | `tauri-plugin-autostart`（LaunchAgent） |
| 系统通知 | `notifyOnComplete` 无发送代码 | notification / osascript |
| 日志 | 无统一日志 | `tauri-plugin-log` + RotationStrategy |
| 窗口状态记忆 | 未实现 | `tauri-plugin-window-state` |
| 更新器 | 自研 HTTPS + SHA-256 | `tauri-plugin-updater` 或沿用自研 |
| 深度链接 | 未实现 | 暂不做 |

---

## 5. 前端 30 页面（UI 已完整迁移，保持原样）

Dashboard · Home · CacheHub · CleanWorkbench · DiskAnalysis · Projects · LargeFiles · Duplicates · InstallerView · History · SourceDetail · AI Hub · Skills · Quarantine · Privacy · Registry · SystemMaintenance · Uninstall · Startup · Process · SystemOptimization · Slim · ContextMenu · SystemOverview · AppManagement · AppUpdates · AiUsage · RuleStore · Settings ·（TrayPanel 组件）

---

## 6. 架构目标（借鉴 mangodisk）

```
src-tauri/
├── crates/
│   ├── cachepal-core/       跨平台领域（唯一真相源，不写 cfg(target_os)）
│   │   ├── scan/ clean/ rule/ safety/ trash/
│   │   ├── diskanalysis/ duplicates/ largefiles/ installer/
│   │   ├── sysmaint/ privacy/ quarantine/ startup/ appupdates/
│   │   └── ai/ skills/ agent/ usage/ state/ archive/ sessionsync/
│   └── cachepal-platform/   OS 特化（macos/windows/linux + contracts）
├── src/commands/            薄 IPC，按域分文件，只做参数/事件/错误转换
├── src/services/            进程内单例：AiRuntime、TaskRegistry、SettingsCache
├── src/events.rs            事件名常量 + typed emit()
└── src/lib.rs               插件初始化 + generate_handler! 注册
```

---

## 7. 迁移顺序

| 阶段 | 内容 | 对应方法数 |
|---|---|---|
| **A 系统底座** | crate 拆分、托盘、单实例、自启、窗口状态、日志、通知、typed 事件 | 基础设施 |
| **B 扫描清理主干** | rule + safety + scan + clean + trash + Undo；TaskService、CleanWorkbench、RuleStore、Refresh | 38+3+10+3 = 54 |
| **C 磁盘与文件分析** | DiskAnalysis、Duplicates、LargeFiles、Installer、CustomCleanup | 16+9+9+8+5 = 47 |
| **D 系统维护** | Uninstall、Privacy、Startup、Process、Registry、Slim、Optimization、Quarantine、RestoreCenter、ContextMenu | 12+6+4+2+3+3+5+7+3+4 = 49 |
| **E AI 与技能** | AiExplain、Skills、AIAgents、AIUsage、Update、AppUpdates、AppCatalog | 4+14+3+2+4+5+3 = 35 |
| **F 设置与收尾** | Settings、Workbench、SystemStatus、Panel、后台 ticker、平台细节、测试 | 10+7+2+1+4 = 24 |

合计 205 方法 + 4 后台 ticker + 系统级能力。

**完成标准**：每阶段删除对应 fixture 分支，前端调用真实 Rust 命令，事件名与 payload 逐字段对齐 bindings DTO。

---

## 8. 风险点

- **安全语义不能丢**：7 级 Risk、`Selectable()`/`DefaultSelected()`、safety deny-list、symlink jail、recency guard、TOCTOU 身份校验必须在 Rust 重建。
- **平台差异**：Windows 32 个特化文件（注册表/WinSxS/右键菜单/MSI 签名），macOS 23 个（APFS/FDA/LaunchAgent/通知）。
- **事件契约**：`task:scan:progress`、`task:clean:item` 等事件名与 DTO 字段必须逐字段对齐。
- **测试缺口**：原 145 个 Go 测试，迁移期同步补 Rust 测试。
- **DMG 打包**：`hdiutil` 弃用警告致 DMG 失败，.app 正常，后续单独修。

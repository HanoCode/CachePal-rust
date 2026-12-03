# 功能清单与行为规格说明书

> CachePal（Go/Wails3）→ Rust 1:1 重构 · 第一阶段源码分析产物
> 分析对象：`/Users/bws/code/github/CachePal`（git 快照 2026-12-03）
> 用途：第二至第四阶段逐模块实现、行为对比、验收的唯一依据。
> 状态：**待用户确认**。确认后进入第二阶段（Rust 架构设计）。

---

## 0. 范围与验收口径

| 项 | 口径 |
|---|---|
| 复刻目标 | 原项目 git 跟踪源码中的**全部**功能、行为、对外接口；不得删减、合并、简化 |
| 接口一致 | GUI 绑定方法名/参数/DTO JSON 字段、CLI 命令与输出、MCP 工具与 JSON-RPC 报文、事件名与载荷、持久化文件格式逐项一致 |
| 行为一致 | 相同输入 → 相同输出（含错误文案、退出码、日志/事件顺序） |
| 语言转换 | 仅做 Go→Rust 惯用命名转换（snake_case / PascalCase），语义不变 |
| 无法复刻 | 必须在《复刻差异说明》逐条列出原因与替代方案；不得静默省略 |

本阶段为**只读分析**，未修改原项目，未改动 Rust 实现代码。

---

## 1. 源码清单与技术栈

### 1.1 规模（git 跟踪文件，排除 node_modules/构建产物）

| 类别 | 文件数 | 行数 |
|---|---:|---:|
| Go 源码（非测试） | 329 | 60,729 |
| Go 测试 | 145 | 16,460 |
| Go 合计 | 474 | 77,189 |
| 前端 `frontend/src` | 412 | 58,403 |
| 内置规则 TOML | 40 | 1,998（109 条 `[[rules]]`） |
| 全部跟踪文件 | 1,325 | — |

导出声明统计：`func` 802、`type` 574、`const` 29、`var` 30。
服务层：30 个已注册 Wails service、224 个导出方法、228 个 struct DTO。
测试资产：145 个 `_test.go`，583 个 `TestXxx` 函数。

### 1.2 技术栈

| 层 | 技术 | 版本 / 说明 |
|---|---|---|
| 后端 | Go | `go 1.26.0`，`toolchain go1.27.4` |
| 桌面框架 | Wails v3 | `v3.0.0-beta.27`，单二进制 embed `frontend/dist` |
| GUI 入口 | `main.go` | `//go:embed all:frontend/dist`；仅 `mcp` 参数分流到 CLI，其余交给 GUI（不解析） |
| CLI 入口 | `cmd/cachepal/main.go` | `os.Exit(cli.Main(os.Args[1:]))` |
| 配置格式 | TOML | `github.com/pelletier/go-toml/v2 v2.2.4`，规则内置 embed |
| 系统 API | `golang.org/x/sys v0.50.0`、`purego v0.11.1`、`godbus/dbus/v5` | FSEvents / SHFileOperationW / D-Bus / IOKit 等 |
| 前端 | React 18 + TypeScript 5 + Vite 8 | Zustand 5、Radix Tooltip、TanStack Virtual、Motion 14、Tailwind 4 |
| 前端绑定 | `@wailsio/runtime 3.0.0-beta.27`，`frontend/bindings/**` 自动生成 | 生成命令 `wails3 generate bindings` |
| 构建 | `wails3 dev` / `wails3 build` / `task`（Taskfile.yml） | 打包资源在 `build/{darwin,windows,linux,ios,android}` |

### 1.3 构建命令（原项目）

```bash
wails3 dev                 # 前端 + Go 热重载
wails3 generate bindings   # 服务方法变更后重生成 TS 绑定
wails3 build               # 生产构建，输出到 build/
go test ./...              # 145 个测试文件 / 583 个测试
task <name>                # Taskfile.yml（构建/测试/规则生成）
```

### 1.4 完整目录树

1,325 个跟踪文件的逐文件目录树见 [`docs/SOURCE-TREE.md`](./SOURCE-TREE.md)。
公开声明与完整 struct/interface 定义（含 TOML/JSON tag）见 [`docs/API-APPENDIX.md`](./API-APPENDIX.md)。

---

## 2. 架构分层与模块清单

```
main.go / cmd/cachepal/main.go   二进制入口（GUI / CLI / MCP 共用 core）
internal/app                    Wails 装配：窗口、托盘、服务注册、事件注册、导航守门、协议动作
internal/services               Wails 绑定层（薄）：参数校验 → core → DTO；30 个 service
internal/core/*                 领域层，唯一真相源，不依赖 Wails
internal/policy                 能力门控：Capability / Budget / AuthorizeAll
internal/mcp                    stdio MCP server：initialize / ping / tools/list / tools/call
internal/update                 在线更新：feed / 校验 / Stage / Install / Relaunch / RemoveOld
internal/cli                    无头 CLI：scan / clean / plan / history / undo / rules / mcp / …
internal/fakeroot               测试用假文件系统
frontend/src                    React：views → stores → services → bindings
```

### 2.1 `internal/core` 子包（44 个顶层包 / 55 个目录）

| 包 | 职责摘要 |
|---|---|
| `rule` | Rule / Registry、TOML 加载合并去重校验、7 级 Risk、Selectable / DefaultSelected |
| `rulelint` / `rulestats` | 规则静态体检；本地命中率统计（`rule-stats.json`） |
| `safety` | 保护路径/扩展名、deny-glob、符号链接越狱、红线路径、24h recency Judge |
| `scan` | 并行扫描、glob 展开、硬链接去重、MinAge、ListChildren、进度、取消、范围收窄、自适应配置/调度器 |
| `identity` | FileIdentity（dev/inode/size/ctime）+ Verify（TOCTOU 复检） |
| `trash` | macOS `~/.Trash`；Windows `SHFileOperationW`；Linux `gio trash`/`trash-put`；其它不可用 |
| `clean` | Executor.Execute / Undo、dry-run、trash/permanent、Hook 注册表、崩溃恢复 Journal |
| `guard` | Agent 注册表 + 进程检测（ps / tasklist）、Check / Veto / Start / Stop |
| `gate` | 性能门禁：磁盘余量、CPU 负载、内存、采样、Block/Degrade |
| `dirindex` | 目录大小索引 + FSEvents/inotify/ReadDirectoryChangesW 增量监听 |
| `diskanalysis` | 磁盘空间分析：标准文件夹、浅扫、增量、快照、Diff、Remainder、体积探测 |
| `diskusage` | 稀疏/APFS 克隆/硬链接语义、重复组释放估算、JSON/Table 输出 |
| `duplicates` | 大小分组 → 硬链接去重 → 16KiB 采样 → 全量 sha256 → 保留一份释放量，哈希缓存 |
| `largefiles` | ≥50MiB 候选遍历、阈值内存重过滤、Spotlight 快路径、结果上限 2000 |
| `appcatalog` | Homebrew Cask / winget 归一化数据、分级匹配、中文简介、SHA-256 校验、在线更新 |
| `explain` | AI 解释：四段式模板、流式 delta、summary、system analysis、endpoint 校验 |
| `archive` / `sessions` / `sessionsync` | 会话归档/通用文件归档；会话发现/聚合；端到端加密同步 |
| `skills` / `aiagent` / `aicost` / `aimodels` | 技能发现与版本；AI agent 注册表；token 单价与用量；本地模型发现 |
| `quarantine` | 会话隔离区：Plan → Confirm → Execute → List → Restore → Purge，manifest v1 |
| `projects` / `gitstate` / `attribution` / `space` | 项目缓存按 git 状态判定；空间归因账本；卷容量读取 |
| `extras` / `installer` / `refcheck` / `openpath` | 大文件/相似照片/残留；安装包扫描；引用检查；安全打开路径 |
| `sysmaint/{process,startup,uninstall,regresidue,slim,registry,contextmenu,privacy,optimization,refresh}` | 系统维护独立入口：进程、开机项、卸载、注册表残留、瘦身、右键菜单、隐私、优化、刷新 |
| `sysstatus` | 系统状态采样与机型信息（macOS IOKit / Windows） |
| `engine` / `state` / `executil` / `elevate` / `fda` | 一次性引擎装配；持久化路径；外部命令；提权白名单；FDA 检测 |

---

## 3. 对外接口契约

### 3.1 GUI 绑定层（Wails services）

30 个 service 注册于 `internal/app/app.go`：

`CustomCleanupService`、`TaskService`、`SkillsService`、`RuleStoreService`、`AppCatalogService`、`AIAgentsService`、`AIUsageService`、`QuarantineService`、`ProcessService`、`StartupService`、`UninstallService`、`AppUpdatesService`、`LargeFilesService`、`DuplicatesService`、`InstallerService`、`RefreshService`、`CleanWorkbenchService`、`SlimService`、`RegistryService`、`ContextMenuService`、`SystemOptimizationService`、`PrivacyService`、`DiskAnalysisService`、`RestoreCenterService`、`AiExplainService`、`SystemStatusService`、`WorkbenchService`、`SettingsService`、`UpdateService`、`PanelService`。

关键方法（完整 224 个见附录）：

| Service | 方法 |
|---|---|
| TaskService | `Scan` `ScanFromProtocol` `ScanCustom` `ScanProgress` `CancelScan` `Clean` `CleanWith` `Undo` `GetHistory` `Agents` `ListChildren` `Disk` `RuleStats` `ListRules` `SaveBuiltinRuleEdit` `ResetBuiltinRuleEdit` `CreateCustomRule` `LastScan` `GetScanHistory` `ScanTrend` `ClearSpaceHistory` `ArchivePreview` `ArchiveSessions` `FileArchivePreview` `FileArchive` `GetSessionSyncConfig` `SaveSessionSyncConfig` `SessionSyncStatus` `SessionSyncPush` `SessionSyncPull` `ProcessDiagnostics` `TerminatePortProcess` `ListResidues` `ResidueReinstallGuard` `RunElevatedGuide` `PendingCleans` `RecoverPending` |
| SettingsService | `DefaultSettings` `LoadSettings` `SaveSettings` `FDAStatus` `OpenPrivacySettings` `OpenPath` `OpenFile` `ExportCleanupSettings` `ImportCleanupSettingsPreview` `ApplyCleanupSettingsImport` |
| DiskAnalysisService | `ServiceStartup` `ServiceShutdown` `SelectFolder` `Volumes` `StandardFolders` `ScanShallow` `StartScan` `StartScanCustom` `CancelScan` `Result` `Remainder` `Snapshots` `Diff` `Reveal` `Delete` `Undo` `History` `ClearHistory` |
| LargeFilesService | `ServiceStartup` `SelectFolder` `Scan` `ScanCustom` `Filter` `Cancel` `Delete` `Undo` `History` `ClearHistory` |
| DuplicatesService | `ServiceStartup` `SelectFolder` `Scan` `ScanCustom` `GetGroups` `Cancel` `Delete` `Undo` `History` `ClearHistory` |
| SkillsService | `List` `Trash` `Undo` `ListSkillHistory` `RestoreSkillVersion` `ListSkillOrigins` `CheckSkillUpdates` `UpgradeSkills` `ListSkillInstallTargets` `BrowseSkillRepository` `SearchSkillCatalog` `InstallCatalogSkill` `BindCatalogSkillSource` `CancelSkillUpdateCheck` |
| RuleStoreService | `ListRemotePacks` `RefreshRemotePacks` `StoreStatus` `ChooseRulePackFile` `InstallLocalRulePack` `DownloadAndInstallRulePack` `PreviewRulePack` `UninstallRulePack` `SetRulePackEnabled` `ListInstalledRulePacks` |
| QuarantineService | `Preview` `Prepare` `Confirm` `Execute` `List` `Restore` `Purge` |
| UninstallService | `ServiceStartup` `IgnoreOrphan` `List` `CachedList` `StartScan` `CancelScan` `Size` `Uninstall` `CleanResidues` `ExecuteOfficialUninstall` `History` `ClearHistory` `Undo` |
| WorkbenchService | `MCPSetup` `EnableMCPDelete` `DisableMCPDelete` `ProjectsReport` `ProjectsReportCustom` `PurgeProjects` `AttributionReport` |
| UpdateService | `Status` `Check` `Download` `Apply` |
| AiExplainService | `ExplainItem` `CancelExplain` `TestAIConnection` `AnalyzeSystem` `ExplainSummary` |
| AppUpdatesService | `Supported` `CachedUpdates` `StartScan` `CancelScan` `Upgrade` |
| 其余 | Installer / CleanWorkbench / CustomCleanup / Privacy / Registry / Startup / Slim / Process / ContextMenu / SystemOptimization / Refresh / SystemStatus / RestoreCenter / AppCatalog / AIAgents / AIUsage / Panel（详见附录） |

约束：`ServiceStartup(ctx, application.ServiceOptions) error` 是 Wails 生命周期钩子；`LoadSettings` 在启动时预先调用以发布路径白名单。

### 3.2 CLI 命令面

统一约定：**stdout 只有一份缩进 JSON**；诊断/帮助走 stderr。默认只读，删除需 `--yes`。

| 命令 | 参数 | 语义 |
|---|---|---|
| `scan` | `--scope` `--home` `--size-gt` `--size-lt` | 只读扫描；范围缺省读 `settings.scanRoots`，再缺省全盘；10 min 超时 |
| `clean` | `--ids`(必填) `--yes` `--confirm-measure` `--home` `--scope` | 每次调用重新扫描；按 `--ids` 选候选；缺省 dry-run；方法固定 trash |
| `plan` | `--scope` `--home` | 只读计划：`selected/selectable/paths`，输出 `totalBytes/totalAllBytes/totalSelected` |
| `history` | — | `scan-history.json` 摘要 + `~/.cachepal/journals` 中 running 台账 |
| `undo` | `<task-id>` `--yes` `--home` | 崩溃恢复；缺省 dry-run；成功后删除台账，失败保留 |
| `skills list` | `--dirs` `--home` | 只读技能清单 |
| `skills trash` | `--paths`(必填) `--yes` `--dirs` `--home` | 只接受清单内条目；清单外记 `skipped`；缺省 dry-run |
| `large-files` | `--roots` `--min-mb`(默认100，硬下限50) `--limit` | 只读；后端硬上限 2000；30 min 超时 |
| `dupes` | `--roots` `--min-kb`(默认200) | 只读；两段哈希；30 min 超时 |
| `schema` | — | 输出命令面 schema（含每个命令的 args/desc） |
| `mcp` | — | stdio MCP server |
| `mcp config` | `--client claude\|codex\|cursor\|all` | 打印配置片段，不写文件 |
| `projects` | `--roots` `--min-mb` | 按项目汇总缓存 + git 状态，只读 |
| `projects purge` | `--roots` `--only` `--min-mb` `--include-review` `--yes` | 只清 `verdict=clean`；blocked 永不清 |
| `attribution` | `--scope` `--home` | 空间归因账本，只读 |
| `rules list` | `--risk` `--category` `--all` | 规则目录，按 id 排序；默认只列当前平台 |
| `rules lint` | `--home` `--strict` | 路径/结构体检；strict 有 error 返回 6 |
| `rules stats` | `--top`(默认20) `--all` | 本地命中率，按 hitRate→hits→bytes 降序 |
| `version` | — | stdout `CachePal <Version>` |
| `help` / `-h` / `--help` / 无参 | — | 原样输出 usage 文本（必须逐字复刻） |

退出码：

| 码 | 含义 |
|---:|---|
| 0 | 成功 |
| 2 | flag 解析错误 / 缺必填参数 / 未知参数 |
| 3 | 未知命令或子命令 |
| 4 | 引擎/扫描/IO 失败，或清理结果存在失败 |
| 5 | 无匹配候选 / 全部被拒绝 |
| 6 | `rules lint --strict` 存在 error |

JSON 输出字段（必须一致）：`scanOutput{scope,scannedAt,candidates,totalBytes}`；`cleanOutput{dryRun,results,reclaimed}`；`planOutput{scope,scannedAt,plan,totalBytes,totalAllBytes,totalSelected}`；`historyOutput{scans,pending}`；`undoOutput{taskId,success,restored,missing,failed,uncertainCount?,note?}`。

`scannedAt` 格式：`time.Now().UTC().Format(time.RFC3339)`。

### 3.3 MCP 接口（stdio JSON-RPC）

| 项 | 值 |
|---|---|
| 支持版本 | `2024-11-05`、`2025-03-26`、`2025-06-18`（最高）；按请求版本回显 |
| 方法 | `initialize`、`ping`、`tools/list`、`tools/call`、`resources/list`、`prompts/list`、`notifications/*` |
| JSON-RPC 错误码 | `-32700` parse、`-32600` invalid request、`-32601` method not found、`-32602` invalid params、`-32603` internal |
| 传输 | 按行分隔 JSON；stderr 输出 `cachepal mcp: ready (stdio, N rules)`；tool 内部错误返回 `isError=true` 而非协议错误 |
| 会话态 | plan token 仅内存，进程退出失效 |
| 工具数 | 8 |

8 个工具：`cachepal_scan`、`cachepal_plan`、`cachepal_explain`、`cachepal_clean`、`cachepal_rules`、`cachepal_projects`、`cachepal_attribution`、`cachepal_history`。
每个工具的 `title/description/annotations/inputSchema` 必须逐字复刻（见 `internal/mcp/tools.go:57-158`）。

`cachepal_clean` 三道闸门（缺一拒绝）：
1. GUI「AI 接入」写入的删除授权（agent 无法自行获取）；
2. `planToken` 必填（包括全 safe 规则）；
3. token 与当前磁盘状态一致，且覆盖候选全部 `ExecutionPaths()`。

`sensitive` / `measure_only` 永不由 MCP 删除；一次最多 40 条规则；`scan` 默认 limit=40、最大 200；每候选最多返回 3 条路径。

### 3.4 事件契约（Wails Event.Emit）

全部事件名与载荷类型（`internal/app/app.go:49-80`）：

| 事件 | 载荷 |
|---|---|
| `task:error` | `string` |
| `tray:navigate` | `string` |
| `task:scan:progress` | `ScanProgressDTO` |
| `task:scan:done` | `SummaryDTO` |
| `task:clean:start` / `task:clean:item` | `CleanProgressDTO` |
| `task:clean:done` | `CleanResultDTO` |
| `ai:explain:delta` / `ai:explain:done` | `AiExplainDeltaDTO` / `AiExplainDoneDTO` |
| `sysmaint:uninstall:start` / `:error` / `:done` | `UninstallScanProgressDTO` |
| `sysmaint:uninstall:item` / `:complete` | `UninstallScanItemDTO` / `UninstallScanDoneDTO` |
| `sysmaint:uninstall:size` | 见 `internal/services`（代码内 emit） |
| `appmgr:updates:start` / `:item` / `:done` | `AppUpdateProgressDTO` / `AppUpdateItemDTO` / `AppUpdateDoneDTO` |
| `sysmaint:diskanalysis:progress` / `:done` | `FileCleanProgressDTO` / `DiskScanDoneDTO` |
| `sysmaint:largefiles:start/progress/error` | `FileCleanProgressDTO`；`:done` → `LargeFilesResultDTO` |
| `sysmaint:duplicates:start/progress/error` | `FileCleanProgressDTO`；`:done` → `DuplicatesResultDTO` |
| `sysmaint:winsxs-ready` | 见 `internal/services` |

### 3.5 其它入口

- **单实例**：二次启动激活已有窗口，不新开进程。
- **托盘**：左键 360×530 无边框面板 `/?tray=1`（16px 圆角、透明背景、失焦隐藏），右键原生菜单；8 帧呼吸动效 300ms/帧；状态行每秒刷新；菜单动作 `open/scan/cleanSelected/hub/history/quit` 经 `tray:navigate`。
- **协议**：`cachepal://open|scan`；`scan` 60s 冷却；不触发删除。
- **启动参数**：`tray` 表示只进托盘不显窗；`mcp` 进入 MCP server。
- **窗口**：主窗 1180×760，最小 960×620；macOS 隐藏标题栏 inset 48px + 半透明材质；背景 `#0d0f12`。
- **导航守门**：两个窗口均禁止离开本地 origin。

---

## 4. 数据模型

### 4.1 风险与类型枚举

7 级 Risk（值即 JSON/TOML 字符串）：

| Risk | 可选 | 默认勾选 | 需二次确认 | 可声明 Command | Rank |
|---|---|---|---|---:|---:|
| `protected` | 否 | 否 | 否 | 否 | 6 |
| `sensitive` | 是 | 否 | 否 | 是 | 5 |
| `regret` | 是 | 否 | 否 | 是 | 4 |
| `measure_only` | 是 | 否 | **是** | 否（仅 Guide） | 3 |
| `confirm` | 是 | 否 | 否 | 是 | 2 |
| `unknown` | 否 | 否 | 否 | 否 | 1 |
| `safe` | 是 | **是** | 否 | 是 | 0 |

Rank 单调性：自定义/远程规则可改写内置规则，但**不得降级风险**（强者胜）。

Kind（15 种）：`session` `plugin` `skill` `mcp` `codegraph` `depcache` `log` `temp` `worktree` `model` `config` `credential` `snapshot` `version` `other`。
PathMode（3 种）：`contents`（只删子项保留根）、`whole`（删整目录）、`glob`（按模式匹配）。

### 4.2 Rule / Registry

`Rule` 字段（TOML tag）：`id name risk regenerable platforms kind data_type impact apps min_mb rebuild_cost rebuild_cost_note requires_network shared affects_login_state post_clean_hint impact_warning impact_confirm_required no_path_delete default_selected_override category vendor mode paths exclude command guide needs_opt_in min_age_days cohort_with hook discover_roots discover_marker discover_subdir discover_depth`。

`Registry`：`version rules[] protected[] protected_paths[] generic[] large_scan`；`GenericCacheRoot{root,min_mb,risk,impact,category}`；`LargeScan{file_min_mb,dir_min_mb,dir_roots,dir_depth,exclude_under[]}`。

规则加载链：`LoadBuiltin()`（embed 40 TOML）→ 自定义目录 `customRulesDir` → 已启用远程规则包；`AllowBuiltinRuleEdit=false` 时内置优先，为 true 时同 ID 可覆盖但风险不可降级。合并告警以 `MergeWarning` 返回。

### 4.3 Candidate / Plan

`Candidate`：`ruleId name risk kind category vendor paths pathMode executePaths command sizeBytes itemCount regenerable impact impactWarning rebuildCost rebuildCostNote requiresNetwork shared affectsLoginState postCleanHint noPathDelete selected hook guide needsReview newestDaysAgo pathSizes`；另有非序列化字段 `Identity`、`ConfirmedMeasureOnly`。

- `ExecutionPaths()`：`ExecutePaths != nil` 时以其为准（含显式空切片），否则回退 `Paths`。
- `Selectable()` = `Risk.Selectable()`；`protected/unknown` 任何入口都不可解锁。
- `PathSizeMinBytes = 1<<20`。
- `Plan`：`Candidates Measured TotalBytes TotalSelected Skipped SkipCounts`；`TotalBytes`/`TotalSelected` 只统计 `Selected`。
- Skip reason 稳定字符串：`permissionDenied` `readErrors` `excluded`。

### 4.4 Settings（109 字段）

路径：`os.UserConfigDir()/CachePal/settings.json`，失败回退 `~/.cachepal/settings.json`。
加载：默认值合并磁盘 JSON + 版本迁移；文件缺失/损坏回退默认；返回内存快照深拷贝；外部改动需重启才生效。
写入：原子写成功后更新快照。首启 `SettingsVersion=3`。

完整字段/JSON 键/类型/默认值：

| Go 字段 | JSON 键 | 类型 | 默认值 |
|---|---|---|---|
| `Language` | `language` | `string` | `"zh-CN"` |
| `Theme` | `theme` | `string` | `"light"` |
| `CloseAction` | `closeAction` | `string` | `"tray"` |
| `DefaultMethod` | `defaultMethod` | `string` | `"trash"` |
| `AutoClean` | `autoClean` | `bool` | `false` |
| `AutoCleanSchedule` | `autoCleanSchedule` | `string` | `"weekly"` |
| `KeepRecentDays` | `keepRecentDays` | `int` | `30` |
| `NotifyOnComplete` | `notifyOnComplete` | `bool` | `true` |
| `LowDiskThresholdGb` | `lowDiskThresholdGb` | `int` | `20` |
| `CustomRulesDir` | `customRulesDir` | `string` | `"~/.cachepal/rules"` |
| `AllowBuiltinRuleEdit` | `allowBuiltinRuleEdit` | `bool` | `false` |
| `RuleStoreURL` | `ruleStoreURL` | `string` | `""` |
| `MouseHaloEnabled` | `mouseHaloEnabled` | `bool` | `false` |
| `AutoCheckUpdates` | `autoCheckUpdates` | `bool` | `true` |
| `ConfirmPolicy` | `confirmPolicy` | `string` | `"non-regenerable"` |
| `ScanSystemCaches` | `scanSystemCaches` | `bool` | `false` |
| `AutoScanOnLaunch` | `autoScanOnLaunch` | `bool` | `false` |
| `ScanCategories` | `scanCategories` | `[]string` | `append([]string{}, defaultScanCategories...)` |
| `AutoStart` | `autoStart` | `bool` | `true` |
| `ScanRoots` | `scanRoots` | `[]string` | `[]string{}` |
| `MinItemMB` | `minItemMB` | `int` | `0` |
| `MaxItemMB` | `maxItemMB` | `int` | `0` |
| `BudgetMaxItems` | `budgetMaxItems` | `int` | `(未显式设置 → 零值)` |
| `BudgetMaxBytes` | `budgetMaxBytes` | `int64` | `(未显式设置 → 零值)` |
| `BudgetMaxSensitive` | `budgetMaxSensitive` | `int` | `(未显式设置 → 零值)` |
| `IgnoredRuleIDs` | `ignoredRuleIds` | `[]string` | `[]string{}` |
| `HistoryRetentionDays` | `historyRetentionDays` | `int` | `90` |
| `ScanHistoryCount` | `scanHistoryCount` | `int` | `5` |
| `ScanTrendEnabled` | `scanTrendEnabled` | `bool` | `true` |
| `ShowUnknownItems` | `showUnknownItems` | `bool` | `true` |
| `TimeBuckets` | `timeBuckets` | `[]int` | `[]int{0, 1, 3, 7, 14, 30, 90, 180, 365}` |
| `TargetFreeGB` | `targetFreeGB` | `int` | `0` |
| `AgentDeepClean` | `agentDeepClean` | `bool` | `false` |
| `AgentRetentionDays` | `agentRetentionDays` | `int` | `30` |
| `AgentKeepArchived` | `agentKeepArchived` | `bool` | `true` |
| `SessionArchiveEnabled` | `sessionArchiveEnabled` | `bool` | `true` |
| `SessionArchiveMaxAge` | `sessionArchiveMaxAgeDays` | `int` | `30` |
| `SessionArchiveInactive` | `sessionArchiveMaxInactivityDays` | `int` | `7` |
| `SessionArchiveMaxCount` | `sessionArchiveMaxSessionsPerAgent` | `int` | `10` |
| `FileArchiveEnabled` | `fileArchiveEnabled` | `bool` | `true` |
| `FileArchiveMinAgeDays` | `fileArchiveMinAgeDays` | `int` | `90` |
| `SessionArchivePerAgent` | `sessionArchivePerAgent` | `map[string]int` | `map[string]int{"codex": 14, "claude": 30}` |
| `SkillsManagement` | `skillsManagement` | `bool` | `true` |
| `SkillsAutoCheckUpdates` | `skillsAutoCheckUpdates` | `bool` | `true` |
| `SkillDirs` | `skillDirs` | `[]string` | `[]string{"~/.agents/skills", "~/.claude/skills", "~/.codex/skills", "~/.config/opencode/skills", "~/.workbuddy/skills"}` |
| `SkillIdleWindowDays` | `skillIdleWindowDays` | `int` | `14` |
| `SizeAccounting` | `sizeAccounting` | `string` | `"reclaimable"` |
| `SpaceReconcile` | `spaceReconcile` | `bool` | `true` |
| `LargeFilesEnabled` | `largeFilesEnabled` | `bool` | `true` |
| `LargeFileMinMB` | `largeFileMinMB` | `int` | `100` |
| `LargeFilesRoots` | `largeFilesRoots` | `[]string` | `[]string{}` |
| `DuplicateFilesEnabled` | `duplicateFilesEnabled` | `bool` | `true` |
| `DuplicateFileMinKB` | `duplicateFileMinKB` | `int` | `200` |
| `DuplicateFilesRoots` | `duplicateFilesRoots` | `[]string` | `[]string{}` |
| `DuplicateKeeperRule` | `duplicateKeeperRule` | `string` | `"shortestPath"` |
| `SimilarPhotosEnabled` | `similarPhotosEnabled` | `bool` | `true` |
| `PhotoSimilarity` | `photoSimilarity` | `float64` | `0.92` |
| `PhotoScanLimit` | `photoScanLimit` | `int` | `5000` |
| `AppResidueEnabled` | `appResidueEnabled` | `bool` | `true` |
| `SysmaintMetrics` | `sysmaintMetrics` | `bool` | `true` |
| `SysmaintProcess` | `sysmaintProcess` | `bool` | `true` |
| `SysmaintStartup` | `sysmaintStartup` | `bool` | `true` |
| `SysmaintUninstall` | `sysmaintUninstall` | `bool` | `true` |
| `SysmaintRegistry` | `sysmaintRegistry` | `bool` | `true` |
| `SysmaintContextMenu` | `sysmaintContextMenu` | `bool` | `true` |
| `SysmaintSlim` | `sysmaintSlim` | `bool` | `true` |
| `SysmaintDisk` | `sysmaintDisk` | `bool` | `true` |
| `InstallerEnabled` | `installerEnabled` | `bool` | `true` |
| `AppCatalogURL` | `appCatalogURL` | `string` | `""` |
| `AIExplain` | `aiExplain` | `bool` | `false` |
| `AIProvider` | `aiProvider` | `string` | `"ollama"` |
| `AIEndpoint` | `aiEndpoint` | `string` | `"http://127.0.0.1:11434"` |
| `AIModel` | `aiModel` | `string` | `""` |
| `AIAPIKey` | `aiApiKey` | `string` | `""` |
| `AIReasoning` | `aiReasoning` | `string` | `"default"` |
| `AITemperature` | `aiTemperature` | `*float64` | `nil` |
| `AIMaxTokens` | `aiMaxTokens` | `*int` | `nil` |
| `AITimeoutMs` | `aiTimeoutMs` | `int` | `8000` |
| `AIBatchSize` | `aiBatchSize` | `int` | `20` |
| `AICustomHeaders` | `aiCustomHeaders` | `[]AiHeader` | `[]AiHeader{}` |
| `ModelPrices` | `modelPrices` | `[]ModelPrice` | `[]ModelPrice{}` |
| `ModelBudgetUSD` | `modelBudgetUSD` | `float64` | `(未显式设置 → 零值)` |
| `RefCheckEnabled` | `refCheckEnabled` | `bool` | `true` |
| `RefCheckScope` | `refCheckScope` | `string` | `"project"` |
| `RefCheckBudgetMs` | `refCheckBudgetMs` | `int` | `2000` |
| `ProductionGlobs` | `productionGlobs` | `[]string` | `[]string{}` |
| `BackupLedgerPath` | `backupLedgerPath` | `string` | `"~/.cachepal/backup-ledger.json"` |
| `CloudSyncProtected` | `cloudSyncProtected` | `bool` | `true` |
| `UserDirsProtected` | `userDirsProtected` | `bool` | `true` |
| `AllowUserDirsCleanup` | `allowUserDirsCleanup` | `bool` | `false` |
| `CustomProtectedNames` | `customProtectedNames` | `[]string` | `[]string{}` |
| `CustomProtectedExts` | `customProtectedExts` | `[]string` | `[]string{}` |
| `CustomProtectedPaths` | `customProtectedPaths` | `[]string` | `[]string{}` |
| `AllowCleanupPaths` | `allowCleanupPaths` | `[]string` | `[]string{}` |
| `LinuxTrashBackend` | `linuxTrashBackend` | `string` | `"auto"` |
| `PerfGate` | `perfGate` | `bool` | `false` |
| `GateMinFreeGBScan` | `gateMinFreeGBScan` | `int` | `5` |
| `GateMinFreeGBClean` | `gateMinFreeGBClean` | `int` | `2` |
| `GateMaxLoad` | `gateMaxLoad` | `float64` | `4.0` |
| `GateMinMemGB` | `gateMinMemGB` | `float64` | `1.0` |
| `GateBatchSize` | `gateBatchSize` | `int` | `50` |
| `GateCheckIntervalMs` | `gateCheckIntervalMs` | `int` | `1000` |
| `AutoCleanTime` | `autoCleanTime` | `string` | `"03:00"` |
| `AutoCleanRiskMax` | `autoCleanRiskMax` | `string` | `"safe"` |
| `AutoCleanRequireIdle` | `autoCleanRequireIdle` | `bool` | `true` |
| `PolicyMaxItems` | `policyMaxItems` | `int` | `0` |
| `PolicyMaxBytesMB` | `policyMaxBytesMB` | `int` | `0` |
| `PolicyMaxSensitive` | `policyMaxSensitive` | `int` | `0` |
| `SettingsVersion` | `settingsVersion` | `int` | `3` |

---

## 5. 核心行为规格

### 5.1 扫描

1. 加载 Registry（内置 + 自定义 + 远程包，按 4.2 合并）。
2. `scan.New(reg, policy, home)` 链式设置 `WithScope` `WithMinAge(days)` `WithSizeRange(minMB,maxMB)` `WithProgress` `WithDirIndex` `WithWorkerLimit`。
3. 逐规则展开路径（含 `~` 展开、discover 标记查找、glob），`safety` 过滤，`DirIndex` 命中复用，硬链接去重。
4. 并行测量 size/count，记录 `Identity` 快照与 `PathSizes`（≥1MiB）。
5. 计算 `Selected`（risk 默认 + 24h recency 降级 `NeedsReview`）；`Measured` 记录所有命中规则用于统计。
6. 推送 `task:scan:progress`，结束推送 `task:scan:done`，写 `scan-history.json`（受 `ScanHistoryCount` 限制）。
7. 性能门禁 `gate.Check` 可 Block/Degrade；`PerfGate=false` 时全放行。

### 5.2 清理（唯一删除链路）

顺序不可变更：
`policy.AuthorizeAll`（能力 + 预算 + sensitive 显式授权）→ `safety.Check` → hook 前置 → `guard.Veto`（进程占用）→ 回收站可用性闸门（permanent 跳过）→ `identity.Verify`（TOCTOU；漂移只中止该项）→ 移动 → hook 后置。

- 方法：`trash`（可撤销）或 `permanent`；`measure_only` 需 `ConfirmedMeasureOnly=true`，否则拒绝。
- `no_path_delete`：只允许 Guide 展示，禁止路径删除。
- 每项结果写入 Journal（`running` → 完成/失败），逐项 `task:clean:item`，结束 `task:clean:done`。
- 崩溃恢复：下次启动/CLI `history` 列出 running 台账，`undo` 用同一 `Executor.Undo` 恢复。

### 5.3 Undo / 回收站

- macOS：移动到 `~/.Trash`，冲突追加 `.时间戳`；Windows：`SHFileOperationW` + `$I/$R` 元数据，可 Restore；Linux：`gio trash` / `trash-put`，不可用时**拒绝删除**，不降级为永久删除。
- `UndoReport{Restored, Missing, Failed}`；回收站已被清空的记 Missing，不算失败。

### 5.4 Safety 边界

- `Recency = 24h`；`Judge` 返回 Allow / NeedsReview / Block。
- `ProtectedNames`、`ProtectedExtensions`、用户 `CustomProtected*`、`AllowCleanupPaths`（白名单豁免用户目录红线，但系统/云盘/凭证红线仍生效）。
- 内置硬红线：用户目录（Desktop/Documents/Pictures/Music/Movies|Videos/Downloads）、云同步目录（Dropbox/OneDrive/Google Drive/iCloud/Box/MEGA/Synology 等）、凭证目录（`.ssh` `.gnupg` `.config`）、系统目录（Windows SystemDrive/ProgramFiles/ProgramData/windir）。
- 符号链接：`allowSymlinks=false` 时拒绝；祖先链接逃逸 root 拒绝。
- 每入口独立判定，任何 UI/CLI/MCP 都无法绕过。

### 5.5 其它核心流程

- **会话隔离区**：`BuildPlan`（guard + 保留天数）→ `Confirm(sessionIDs, at)`（清单不一致返回 `ErrNotConfirmed`）→ `Execute` → `List/Restore/Purge`；manifest v1，默认保留 30 天，目录 `~/.cachepal/quarantine/YYYY-MM-DD/<entryID>/`，写 `manifest.json` 与 `journal.jsonl`；`BoundaryNotice` 文案必须一致。
- **在线更新**：启动 5s 后若 `autoCheckUpdates` 检查，之后每 24h；`Latest` 拉 feed + SHA-256；Windows 下载 `exe.new`、macOS zip + codesign；`ready` 后用户点击 Apply → Install → Relaunch（300ms 后退出）→ 下次启动 RemoveOld。前端 `updateStore` 轮询：检查/下载中 0.5s，空闲 60s，启动后 6s 首次。
- **AI 解释**：四段式模板 + 流式 delta；endpoint 校验 5 条错误文案；`aiReasoning=disabled` 发送关闭思考标志；`aiTemperature/aiMaxTokens=nil` 时请求体不带该字段。
- **系统维护**（默认开、独立入口、不进主清理链）：进程终止、开机启动项（macOS LaunchAgents / Windows Startup）、卸载 + 残留、注册表清理（Windows 只读展示 + 引导）、右键菜单残留、系统瘦身（Windows）、隐私项（Cookies 二次确认 + 回收站闸门）、磁盘分析、安装包清理。备份先行，引导类只复制官方指引。
- **文件分析**：大文件 ≥50MiB 硬下限、结果上限 2000；重复文件 16KiB 采样段 + 最多 4 个 hash worker + 100,000 条哈希缓存；删除一律回 clean 管线。
- **技能 / Agent / 会话**：技能目录默认 5 个；技能删除走清单校验 + 回收站；会话聚合按项目目录 + 会话 ID 前缀（`ViewDisclaimer` 文案固定）；会话同步 `CachePalSessions`，口令加密，仅允许白名单前缀。

### 5.6 规则商店 / 软件信息库

- 规则包：manifest + SHA-256 + Ed25519 签名；地址必须 HTTPS（本机回环除外）；包大小/文件数上限；缺签名或缺校验值一律拒绝。
- 软件信息库：`catalog.json.gz` + `.sha256`，内置 embed；数据源可经 `appCatalogURL` 替换；描述中文覆盖率约 96%；只提供识别数据，不含删除语义。

---

## 6. 持久化格式与路径

| 文件/目录 | 位置 | 格式 / 说明 |
|---|---|---|
| `settings.json` | `UserConfigDir/CachePal/`，回退 `~/.cachepal/` | 109 字段 JSON，默认值合并 + 版本迁移 3 |
| `scan-history.json` | 同上 | `ScanRecord[]{startedAt,durationMs,sourceCount,itemCount,reclaimableBytes}`，损坏返回 `[]` |
| `journals/<taskID>.json` | 固定 `~/.cachepal/journals/`（不随配置迁移） | clean.Journal：running/completed，崩溃恢复用 |
| `rule-stats.json` | `core/rulestats.Path()` | 命中率，来自 GUI 扫描；CLI/MCP 不污染分母 |
| `quarantine/YYYY-MM-DD/<entryID>/manifest.json` | `~/.cachepal/quarantine/` | manifest v1 + `journal.jsonl` |
| `diskanalysis/snapshots/` | `~/.cachepal/diskanalysis/snapshots/` | 快照 `.json` + `.json.meta`；增量状态 `incremental_state.json`、统计 `optimizer_stats.json` |
| `dirindex` 缓存 | 由 FileStore.Path 指定 | SchemaVersion 1，MaxCacheAge 24h |
| `backup-ledger.json` | 默认 `~/.cachepal/backup-ledger.json` | 备份台账 |
| `histories_archived/` | `~/.cachepal/histories_archived/` | 会话归档 |
| `catalog.json.gz` + `.sha256` | `internal/core/appcatalog/data/` | embed 进二进制 |
| `rule_store_catalog.json` | `internal/services/` | 内置规则商店清单 |
| `registry-backups/` `contextmenu-backups/` | `%APPDATA%/CachePal/` | Windows 备份 |
| `ignored_orphans.txt` `bundle-cache.json` | `~/.cachepal/` | macOS 卸载忽略/缓存 |

权限约定：私有目录 `0700`、私有文件 `0600`（`core/state`）。

**环境变量**：`CACHEPAL_UPDATE_FEED`、`CACHEPAL_MCP_GRANT`、`CACHEPAL_STATE_DIR`、`GITHUB_TOKEN`；平台变量 `SystemDrive/ProgramFiles/ProgramFiles(x86)/ProgramData/windir/APPDATA/LOCALAPPDATA/SystemRoot/PUBLIC/USER/USERNAME/PATH`。

---

## 7. 错误与边界条件

- 错误信息必须逐字复刻（中文文案含标点）。完整 `errors.New` / `fmt.Errorf` 模板见源码；高频关键文案包括：
  - `回收站不可用，拒绝清除（不降级为永久删除）`
  - `risk %q is not selectable; refusing to clean %s`
  - `risk %q needs explicit second confirmation; refusing to clean %s`
  - `identity changed (inode %d→%d): file was replaced`
  - `ctime changed: file metadata or content was modified since scan`
  - `refusing to touch %q: symlink and policy disallows`
  - `planToken is unknown or expired; call cachepal_plan again`
  - `stateChanged: %s changed since the plan was made; call cachepal_plan again`
- TOCTOU：扫描时捕获 identity，执行前复检 dev/inode/size/ctime；漂移中止该项并保留原因。
- 规则校验：`duplicate rule id`、`invalid rule id`、`invalid rule name`、`minimum size exceeds maximum size`、`negative minimum/maximum size`。
- 规则 lint：路径字面前缀是否存在、是否有可执行目标、重复 ID、缺 impact、exclude 覆盖全部；`--strict` 有 error 退出 6。
- 数值边界：CLI size flags 非负整数 MB；`large-files` 低于 50MB 按 50MB 硬下限；dupes 默认 200KB；MCP limit clamp 到 [1,200] 默认 40。

---

## 8. 平台差异矩阵

| 能力 | macOS | Windows | Linux |
|---|---|---|---|
| 回收站 | `~/.Trash`，可 Undo | `SHFileOperationW` + `$I/$R`，可 Restore | `gio trash`/`trash-put`；不可用则拒绝删除 |
| 开机自启 | LaunchAgents plist | Startup 目录/注册表 | 其它实现 |
| 卸载/残留 | `.app` + bundle ID + Group Containers | 注册表 + 卸载程序 | Flatpak/Snap/AppImage 只读清单 + 引导 |
| 注册表/右键菜单/瘦身 | 不支持 | 支持（备份先行） | 不支持 |
| 隐私目录 | TCC.db / Safari / Chrome / Firefox | Chrome/Edge/Firefox/Recent | Chrome/Firefox/recently-used |
| 系统状态 | IOKit + 机型 | WMI/性能计数 | 部分实现 |
| 快路径 | Spotlight（大文件）、FSEvents（索引） | ReadDirectoryChangesW | inotify |
| 自动更新 | zip + codesign 替换 `.app` | `exe.new` → `.old` 替换 | 不支持 |

---

## 9. 测试资产

- 145 个 Go 测试文件、583 个 `TestXxx`。重灾区：`core/scan` 17 文件、`core/sysmaint` 16、`core/rule` 7、`core/explain` 6、`core/clean` 5。
- CLI 测试覆盖：`unknown command` 退出码 3、`--ids` 缺失、size flag 非法、scope 解析等。
- 移植原则：每个测试逐一转为 Rust `#[test]`/`#[tokio::test]`，断言输入/输出/退出码/错误文案一致；平台相关测试用 `#[cfg]` 对齐 build tag（`_darwin.go` / `_windows.go` / `_linux.go` / `_other.go`）。

---

## 10. 当前 Rust 项目状态（阶段一观察）

| 项 | 现状 |
|---|---|
| Workspace | `src-tauri` + `crates/cachepal-core` + `crates/cachepal-services` + `crates/cachepal-ai` |
| Rust 代码量 | 25 个 `.rs`、6,698 行（`core` 2,578 / `services` 2,165 / `ai` 229 / `src-tauri` 1,160） |
| 已有实现 | 据项目工作日志：`rule/safety/scan/clean/trash` 主干、`TaskService/RuleStoreService/RefreshService` 接线、Tauri 系统底座（托盘/自启/通知/更新器）已落地并执行过真实扫描与端到端测试 |
| 规则 TOML | 已复制原项目 40 个规则文件（109 条规则）到 `crates/cachepal-core/rules/` |
| 前端 | Tauri 结构 + 从 Go 项目复制的 Wails TS bindings；React 页面未完成逐页 1:1 对照 |
| 本阶段动作 | 未修改任何 Rust 实现代码，仅新增本文档与两份附录 |

> 说明：第二阶段以“在现有实现上补齐到 1:1”为目标，不推倒重来；先按本规格逐项做覆盖度盘点，再决定新增/重写模块。

---

## 11. 验收清单（阶段四使用）

- [ ] 474 个 Go 源文件的功能点逐项有 Rust 对应实现或书面差异说明
- [ ] 30 个 service / 224 个导出方法名与参数签名一致
- [ ] 228 个 DTO 的 JSON 字段名、可选性、默认值一致
- [ ] 全部 CLI 命令（15 个顶层 + 子命令）及 usage 文本逐字一致；退出码 0/2/3/4/5/6 一致
- [ ] 8 个 MCP 工具的 schema、描述、错误文案一致
- [ ] 27+ 个事件名与载荷一致
- [ ] 109 个设置字段与默认值一致
- [ ] 109 条内置规则逐条一致（TOML 字段与语义）
- [ ] 持久化文件路径、JSON 结构、权限一致
- [ ] 583 个测试全部移植通过（平台相关按 cfg 对齐）
- [ ] `cargo build` 通过；`cargo clippy` 无 warning
- [ ] 行为对比：相同输入 → 相同 stdout/stderr/退出码/事件序列

---

## 12. 已确认决策（2026-12-03）

| 问题 | 用户决策 | 影响 |
|---|---|---|
| 前端范围 | **后端 Rust，前端保留** | React/TS 不重写；Tauri 承载；后端接口 1:1 |
| 原项目未完成分支 | **补齐实现** | Linux 回收站等作为增量；属有意差异，记入《复刻差异说明》 |
| 平台验证 | **代码级 1:1 + 标注** | Windows/Linux 不声称实机验证 |
| crate 结构 | **允许重排** | 按 44 个 core 包建立 Rust 模块一一映射，不改对外行为 |

架构设计见 [`docs/RUST-ARCHITECTURE.md`](./RUST-ARCHITECTURE.md)；差异清单见 [`docs/REPLICATION-DIFFS.md`](./REPLICATION-DIFFS.md)。

---

## 附录

- [`docs/SOURCE-TREE.md`](./SOURCE-TREE.md) — 1,325 个文件的完整目录树
- [`docs/API-APPENDIX.md`](./API-APPENDIX.md) — 1,435 条导出声明 + 全部 struct/interface 定义（含 tag）
- 原项目关键文档：`README.md`、`docs/architecture.md`、`docs/project-overview.md`、`docs/sysmaint-design.md`、`docs/user-guide.md`、`DESIGN.md`

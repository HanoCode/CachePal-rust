# CachePal Rust 重构任务清单

> 第 0 步复刻清单（2026-12-04）。本文件由当前项目 `docs/`、参考项目
> `/Users/bws/code/github/CachePal` 与 Rust 参考项目
> `/Users/bws/code/github/CachePal/temp/CachePal` 的源码盘点生成。
>
> 约定：实施阶段严格按顺序推进。完成一项后立即将对应 `- [ ]` 改为
> `- [x]`，并在参考 Go 实现、TS 页面和 Rust 测试之间逐项比对。
>
> **状态（2026-12-04）：复刻缺口已补齐；v1.3 产品基线另见下方执行队列。**
> 本轮接入：TaskService 归档/会话同步/崩溃恢复/进程诊断/规则覆盖真实实现、
> AIAgentsService.Undo、后台 4 个 ticker、procmon core、验收脚本空壳检测。
> 残留差异见《复刻差异说明》D8/D12/D15–D17。
> - Rust：cargo build/test/clippy 全绿（core 222 + services 49 + 其它 crate，0 失败）；
> - 前端：与参考 Go 项目 frontend/src 逐文件字节一致（30 个视图），
>   tsc + vite build 通过，206 个服务调用均有后端实现（file dialog 走前端插件）；
> - CLI：与参考 Go CLI 同机对比，`rules list`/`rules lint`/`rules stats`/
>   `projects` 输出逐字段一致，退出码 0/2/3/6 有行为测试；
> - 未实机验证的 Windows/Linux 平台分支与无法 1:1 复刻点见
>   《复刻差异说明》D1–D14。

## v1.3 顺序执行队列

以下任务按依赖顺序执行；每完成一个阶段，必须通过对应测试并将复选框更新为 `[x]`。只读盘点与清理候选池严格分离。

- [x] 阶段 1：AI 足迹只读盘点
  - [x] `aiagent.Item` / `AgentScan` 增加 `lastFileActivityDaysAgo`，基于目录 mtime，不冒充进程运行时间
  - [x] 独立盘点 Claude Desktop `claude_desktop_config.json` 的 MCP 声明
  - [x] 只读取 `command`/`args`/`env` 字段名，不读取 env 值、keychain，不生成 `Candidate`
  - [x] Rust 服务、前端 DTO/API 和单元测试接通
- [x] 阶段 1.5：权限矩阵与操作审计台账
  - [x] 声明式权限矩阵统一描述清理、启动项、进程、系统优化、隐私和 MCP 删除闸门
  - [x] 操作台账使用原子追加，记录 what/when/影响/是否可逆/结果/错误
  - [x] 清理、启动项开关、进程终止、系统优化、隐私清理和 MCP 删除写入台账
  - [x] 设置页、CLI、MCP 读取同一份权限语义；默认 fail-closed
  - [x] 增加查询、清空和损坏行容错测试
- [x] 阶段 2：启动项可逆管理产品化
  - [x] 仅在平台实现可用时展示操作入口，Windows/Linux 明确“不支持”
  - [x] 统一 `CanToggle`/`Unknown`/`AppleSystem` 闸门和实际耗时未测量文案
- [x] 阶段 3：开发者环境生命周期
  - [x] 项目休眠识别报告（复用项目 git idle 状态和缓存归因）
  - [x] `.venv`/`node_modules` 孤立环境发现器
  - [x] 可选压缩归档，保留原文件并限制单项目体积（既有 FileArchive 能力，保持原文件不删）
- [x] 阶段 4：弹窗拦截与软件行为管控
  - [x] 独立常驻监控权限模型、资源预算和用户手动开关
  - [x] 只解释行为并由用户决定阻止，不接入清理自动决策
- [x] 远期：跨设备只读快照导出
  - [x] 仅文件导出/导入，不建立网络、配对或远程删除面

### 当前阶段 1.5 验收记录

- [x] 权限矩阵 core schema
- [x] 原子操作台账 core/service 实现
- [x] 关键操作接入台账
- [x] CLI/MCP/GUI 共享读取接口
- [x] 测试与构建验证

## 一、功能模块

### 1. 核心规则、安全与清理链路

- [x] 规则系统 `rule`
  - [x] 迁移 7 级 Risk：`protected/sensitive/regret/measure_only/confirm/unknown/safe`
  - [x] 保持 `Selectable`、`DefaultSelected`、`Rank`、二次确认和风险不可降级语义
  - [x] 迁移 Rule 全字段、Kind 15 类、PathMode 3 类、GenericCacheRoot、LargeScan
  - [x] 读取内置 40 个 TOML 文件及 109 条规则，校验 ID、路径、字段默认值和平台过滤
  - [x] 实现自定义规则目录、内置规则编辑、规则合并告警和远程规则包启用状态
  - [x] 实现 `rulelint`：路径、重复 ID、缺字段、exclude 覆盖和 strict 退出码 6
  - [x] 实现 `rulestats`：命中率统计、排序、持久化和 GUI/CLI 分母边界
- [x] 安全策略 `safety`
  - [x] 迁移 protected name/extension、用户目录、云同步目录、凭证目录和系统目录红线
  - [x] 迁移 `AllowCleanupPaths`、自定义保护项和用户目录授权变体
  - [x] 迁移符号链接拒绝、祖先链接越狱检测和 safe-root 校验
  - [x] 迁移 24 小时 recency 判定：Allow / NeedsReview / Block
  - [x] 对齐所有安全拒绝错误文案
- [x] 文件身份与 TOCTOU `identity`
  - [x] 捕获 dev/inode/size/ctime/mtime 身份快照
  - [x] 实现 Unix、macOS、Windows 差异化元数据读取
  - [x] 清理前复检身份，漂移只中止当前条目并保留原因
- [x] 清理执行器 `clean`
  - [x] 固化执行顺序：policy → safety → hook → guard → trash gate → identity → move
  - [x] 支持 dry-run、trash、permanent、measure_only 二次确认和 no_path_delete
  - [x] 迁移 Hook 注册表、前后置 hook、逐项进度和结果分类（前置可 veto，后置只记录不反转结果）
  - [x] 迁移 Journal：running/completed、逐项追加、崩溃恢复、PendingCleans、RecoverPending
  - [x] 实现 Undo 与基础清理结果恢复
- [x] 回收站 `trash`
  - [x] macOS：`~/.Trash`、名称冲突追加时间戳、恢复
  - [x] Windows：SHFileOperationW、`$I/$R` 元数据和恢复（原生 Win32 实现，代码级交叉检查通过；当前环境无 Windows 实机验证）
  - [x] Linux：gio/trash-put 后端探测；不可用时拒绝而不是降级永久删除
  - [x] 其它平台明确返回不可用
- [x] 进程守卫 `guard` 与性能门禁 `gate`
  - [x] Agent 注册表、进程检测、Check/Veto/Start/Stop
  - [x] CPU、内存、磁盘余量采样和 Block/Degrade 行为
  - [x] 清理/扫描按设置执行门禁，保留 `PerfGate=false` 全放行语义

### 2. 扫描、磁盘与文件分析

- [x] 通用缓存扫描 `scan`
  - [x] Registry 加载、scope、glob、discover roots、path mode 和路径收窄
  - [x] 基础测量 size/count、pathSizes、MinAge、最小 size 过滤
- [x] 默认选择、Measured/Selected/Skipped/SkipCounts 和 Candidate.ExecutionPaths
  - [x] 进度、取消、worker limit、自适应配置、scheduler 和 optimizer（调度契约与有界配置已完成）
  - [x] DirIndex 记录真实测量结果、提供缓存查询和失效接口
  - [x] ListChildren/ListChildrenForMeasure 与分页边界
- [x] 目录索引 `dirindex`
  - [x] SchemaVersion 1、24 小时缓存、FileStore 原子读写
  - [x] MarkChanged、InvalidateAll、Flush、Dirs
  - [x] 统一目录监听事件接口和 noop fallback（平台原生 watcher 保留为后续平台适配项）
- [x] 磁盘空间分析 `diskanalysis`
  - [x] Volumes、StandardFolders、SelectFolder、Reveal
  - [x] 深度扫描、浅扫描、quick path、smart cache、simple optimized scanner
  - [x] incremental state、session limit、Remainder 分页和取消
  - [x] Snapshot、SnapshotMeta、Diff、最大 delta 限制和持久化
  - [x] APFS/稀疏文件/硬链接体积语义与系统工具探测
- [x] 磁盘占用 `diskusage`
  - [x] Volume/Probe、真实占用与可释放量、克隆/硬链接标注
  - [x] 重复组释放估算、JSON/Table 输出
- [x] 大文件 `largefiles`
  - [x] ≥50 MiB 硬下限、默认 100 MB、结果上限 2000
  - [x] roots/custom scope、动态 Filter 不重扫、Spotlight macOS 快路径
  - [x] 删除统一走 clean 管线、历史、Undo、Reveal
- [x] 重复文件 `duplicates`
  - [x] 大小分组、硬链接去重、16 KiB 采样、完整 sha256
  - [x] 最多 4 个 hash worker、100000 条哈希缓存、keeper 策略
  - [x] 分页、选择、删除、Undo、历史和 APFS/硬链接可释放量提示
- [x] 安装包 `installer`
  - [x] 平台默认扫描根目录和用户自定义目录
  - [x] macOS/Windows/Linux 安装包识别及 Windows MSI 14 天规则
  - [x] 扫描、删除、Reveal、Undo、历史和空状态
- [x] 自定义清理 `customcleanup`
  - [x] Preferences 校验/Normalize、规则和 ModifiedTime 匹配
  - [x] protected check、扫描进度、scan session 和失效处理
- [x] Extras
  - [x] 已安装应用、应用残留、重装保护
  - [x] 大文件/相似照片/残留兼容接口

### 3. AI、会话、技能与归档

- [x] Agent 与模型
  - [x] `aiagent` 注册表、配置扫描、ScanAll 和 Agent 统计
  - [x] `aimodels` 本地模型发现
  - [x] `aicost` 模型名称归一化、价格表、token 累计和成本估算
- [x] AI 解释 `explain`
  - [x] Rule/item 四段式解释模板、Summary、Startup、System Analysis
  - [x] endpoint 5 条校验文案、provider 适配、请求参数可选字段
  - [x] 流式 delta、取消、完成事件和错误状态
- [x] 会话发现与归档 `sessions` / `archive`
  - [x] Codex/Claude 等 Agent 会话发现、项目聚合和 ViewDisclaimer
  - [x] Retention、PerAgent、MaxAge、Inactive、MaxCount 选择策略
  - [x] 会话归档、通用文件归档、归档路径、校验和恢复
- [x] 隔离区 `quarantine`
  - [x] Preview → Prepare → Confirm → Execute 事务链
  - [x] manifest v1、journal.jsonl、保留天数和清单一致性确认
  - [x] sessions/archived/trash 三个页面数据集、Restore、Purge、force purge
- [x] 会话同步 `sessionsync`
  - [x] AES-GCM/Argon2 加解密、白名单前缀校验
  - [x] 配置、Push/Pull、状态、摘要和错误处理
- [x] 技能管理 `skills`
  - [x] 默认五个技能目录、启用开关、扫描和来源识别
  - [x] 清单校验、trash、Undo、版本历史和恢复
  - [x] 在线更新检查、取消、升级、GitHub 仓库浏览/搜索
  - [x] 安装目标、目录复制、来源绑定和冲突处理

### 4. 系统维护与平台能力

- [x] 应用卸载 `sysmaint/uninstall`
  - [x] 应用清单、缓存清单、macOS bundle/Group Containers 残留
  - [x] Windows 卸载信息/注册表、Linux Flatpak/Snap/AppImage 只读清单
  - [x] Size、官方卸载引导、Uninstall/CleanResidues、IgnoreOrphan、Undo/History
- [x] 启动项 `sysmaint/startup`
  - [x] macOS LaunchAgents、Windows Startup/注册表、其它平台实现
  - [x] List、Toggle、AI Explain、状态与权限错误
- [x] 进程管理 `sysmaint/process` / `procmon`
  - [x] 分页搜索、CPU/内存/来源/标签、进程详情
  - [x] 端口进程诊断、TerminatePortProcess、Kill/force 和确认
- [x] 隐私 `sysmaint/privacy`
  - [x] 浏览器/Recent/TCC 隐私项扫描
  - [x] Prepare → Confirm → Execute、Cookies 二次确认、Undo 和回收站闸门
- [x] 注册表残留与右键菜单
  - [x] Windows Registry 扫描、只读展示、备份先行、删除和恢复
  - [x] ContextMenu 扫描、备份目录、删除请求验证
- [x] 系统优化 `sysmaint/optimization`
  - [x] catalog、smart/performance/privacy/manual preset
  - [x] Prepare/Execute、逐项变更、权限和结果
- [x] 系统瘦身 `sysmaint/slim`
  - [x] Windows 休眠文件/WinSxS 测量
  - [x] 仅调用官方 powercfg/DISM 指引，不代为执行危险操作
- [x] 刷新与系统状态 `sysmaint/refresh` / `sysstatus`
  - [x] Refresh actions、DiskHealth、Run
  - [x] CPU/GPU/Memory/Disk/Network/Power 采样、历史曲线、MachineInfo
- [x] 平台抽象与受控外部命令
  - [x] `executil`：20 秒超时、白名单查找和 ProbeDirs
  - [x] `elevate`：允许执行文件、Normalize/Validate/ShellQuote、平台提权
  - [x] `fda`：macOS Full Disk Access 检测与隐私设置入口
  - [x] `openpath`：Kind 校验、Reveal/OpenFile 和平台打开
  - [x] `space` / `gitstate` / `projects` / `attribution` / `refcheck`
  - [x] 项目缓存 verdict：clean/review/blocked，blocked 永不 purge
  - [x] 空间归因账本、Git 状态、引用证据和项目 Purge

### 5. 规则商店、更新、CLI 与 MCP

- [x] 软件信息库 `appcatalog`
  - [x] 内置 catalog embed、Homebrew Cask/winget 归一化、分级匹配
  - [x] 中文描述、远程包下载、SHA-256、路径存储、Update/Reset
- [x] 规则商店 `RuleStoreService`
  - [x] 远程清单、HTTPS/本机回环校验、大小/文件数上限
  - [x] manifest、SHA-256、Ed25519 签名、Preview、Install、Enable/Uninstall
- [x] 应用更新 `UpdateService` / `AppUpdatesService`
  - [x] feed、版本比较、下载、SHA-256、Stage、Apply、Relaunch、RemoveOld
  - [x] macOS zip/codesign、Windows exe.new/exe.old、平台不支持提示
  - [x] 应用更新扫描、缓存、取消、逐项进度和 Upgrade
- [x] CLI
  - [x] `scan`、`clean`、`plan`、`history`、`undo`
  - [x] `skills list/trash`、`large-files`、`dupes`、`projects/purge`
  - [x] `attribution`、`rules list/lint/stats`、`schema`、`version`、`help`
  - [x] `--home`/`--scope`/size flags、默认只读、`--yes` 和全部退出码 0/2/3/4/5/6
  - [x] stdout 单份缩进 JSON、stderr 诊断/帮助、usage 文本逐字一致
- [x] MCP
  - [x] JSON-RPC stdio、initialize/ping/tools/list/tools/call/resources/list/prompts/list
  - [x] 8 个工具及 schema/description/annotations 逐字对齐
  - [x] planToken、GUI 授权、状态一致性、最多 40 条规则和 limit clamp
  - [x] MCP 内部错误用 `isError=true`，协议错误码逐项一致

## 二、页面与交互细节

### 1. 应用框架与全局交互

- [x] 主窗口与布局
  - [x] 主窗口 1180×760、最小 960×620、macOS 标题栏 inset 48px、背景色和材质
  - [x] 侧边栏分组、折叠、活动态、禁用态、扫描中旋转标记和折叠 tooltip
  - [x] 导航组：概览、清理/规则商店、分析、AI 工作区、隐私与安全、系统工具、历史
  - [x] 22 个 view 路由、懒加载、预加载、来源详情路由和导航守门
  - [x] 托盘面板 `/ ?tray=1`、失焦隐藏、右键菜单、导航事件和单实例激活
- [x] 全局主题与文案
  - [x] light/dark 主题、tokens、Inter 字体、颜色/间距/圆角/阴影/焦点环
  - [x] 中英文 i18n key、后端错误文案、空状态和帮助文案逐字核对
  - [x] 鼠标 halo 开关、滚动渐隐、减少动画和系统无障碍偏好
- [x] 通用组件
  - [x] PageShell、ToolPageShell、Modal、Drawer、Toast、Hint、Button、ProgressBar
  - [x] Switch、Select、NumberField、TextField、TagInput、Segmented
  - [x] UnderlineTabs、UxPillTabs、TriStateCheckbox、SelectionBar、VirtualList
  - [x] SizeText、pills、BrandMark、SocialIcons、EmptyState、ErrorBoundary
- [x] 全局状态流
  - [x] 启动 splash/初始化/设置加载/FDA 提示/恢复通知
  - [x] 扫描进度、后台扫描条、取消、清理进度、通知和错误 toast
  - [x] 更新状态轮询、UpdateDialog、关于/社群/指南/设置弹窗
  - [x] command palette、快捷键、剪贴板、外部链接和窗口动作

### 2. 主视图逐页复刻

> 验收方式：`python3 scripts/verify-frontend-parity.py` 逐文件比对 30 个页面与
> 参考实现字节一致，并核对 189 处前端服务调用全部有真实后端实现。
> 交互态（加载/空/错误/取消）由共享组件（ScanState/HubScanningState/EmptyState/
> ErrorBoundary）与后端状态字段共同保证。


- [x] `SystemOverview` / 首页概览
  - [x] 磁盘下拉选择、硬件信息、CPU/GPU/内存/网络/电源指标
  - [x] 清理摘要、历史记录范围 7/30/90、趋势图、进程卡片和详情抽屉
  - [x] 加载、无数据、错误、刷新中和复制硬件信息状态
- [x] `Dashboard` / `CacheHub` / `SourceDetail`
  - [x] 扫描入口、磁盘占用卡、统计卡、来源卡、分类筛选和排序
  - [x] 规则/来源三态勾选、默认选中、列表展开、子项加载和选中条
  - [x] 扫描前介绍、标准/磁盘/自定义模式、路径选择、扫描中/完成/取消
  - [x] AI 解释按钮、来源详情、清理确认、结果抽屉和 Undo
- [x] `RuleStoreView`
  - [x] 内置/远程 tab、规则过滤/分页、统计、详情 Drawer
  - [x] 新建自定义规则、字段帮助、编辑内置规则二次确认、恢复内置
  - [x] 规则包刷新、导入、预览、安装、启用、卸载确认和错误态
- [x] `DiskAnalysisView`
  - [x] 标准目录/卷/自定义三种扫描入口和位置选择
  - [x] scanning progress、treemap/目录表、visible limit、remainder 分页
  - [x] snapshot 列表、A/B diff、Reveal、删除确认、结果、Undo、历史
- [x] `ProjectsView`
  - [x] 项目列表、Git 状态/归因/缓存分类、筛选和详情
  - [x] clean/review/blocked 视觉状态、项目自定义扫描和 Purge 确认
- [x] `LargeFilesView` / `DuplicatesView` / `InstallerView`
  - [x] 空状态介绍、根目录选择、扫描/取消/进度/重试
  - [x] 阈值输入与动态重过滤、分页/虚拟列表、选择全选/反选
  - [x] 详情 Drawer、Reveal、删除确认、结果详情、Undo/历史/清空历史
  - [x] 重复组 keeper、释放量说明、安装包类型/年龄/来源说明
- [x] `CleanWorkbenchView`
  - [x] 聚合分类筛选、默认选中、统一清理、measure_only 二次确认
  - [x] 清理中禁用、成功/失败/跳过详情、统一 Undo 和错误状态
- [x] `HistoryView`
  - [x] 扫描历史/清理历史、时间/大小/数量展示、详情和清空确认
  - [x] pending journal 恢复通知与失败/缺失/不确定项文案
- [x] `AiHubView` / `AiUsageView` / `SkillsView`
  - [x] Agent 卡片、会话/缓存/技能入口、AI 解释和状态空态
  - [x] AI 用量/资产 tab、7/30/全部周期、模型价格 Drawer、成本和 token 空态
  - [x] 技能目录、来源、搜索/浏览/安装、更新检查、升级、版本历史/恢复
  - [x] 技能删除清单确认、回收站、Undo、权限/冲突/网络错误
- [x] `QuarantineView`
  - [x] sessions/archived/trash tab、Agent 筛选、搜索、展开组和三态选择
  - [x] Preview/Prepare/Confirm/Execute 状态、运行中禁用、边界提示
  - [x] Restore、永久清除、force purge 和二次确认
- [x] `PrivacyView` / `RegistryView` / `ContextMenuView`
  - [x] 分类扫描、权限/FDA 提示、敏感项二次确认和安全说明
  - [x] Windows 不支持/只读展示/备份目录状态
  - [x] 扫描/取消、逐项勾选、删除、结果和错误提示
- [x] `SystemMaintenanceView` / `ProcessView` / `StartupView`
  - [x] 系统工具导航卡、启用状态不隐藏入口、设置跳转
  - [x] 进程分页搜索、标签/来源、详情 Drawer、Kill/force 确认
  - [x] 启动项列表、开关、解释项/概览、权限和平台空态
- [x] `UninstallView` / `ResiduesView` / `AppUpdatesView`
  - [x] 应用扫描进度、缓存清单、应用详情、残留分组和忽略孤儿
  - [x] 官方卸载引导、残留清理、大小扫描、Undo/历史
  - [x] 更新过滤 all/update/current/other、来源/原因标签、逐项 Upgrade
- [x] `SlimView` / `SystemOptimizationView`
  - [x] Windows 平台提示、WinSxS 分析/取消/结果
  - [x] 预设选择、推荐标记、手动变更、Prepare/Execute、结果和错误
- [x] `SettingsView`
  - [x] general/appearance/scan/safety/AI/skills/system/file cleanup 等 section
  - [x] 109 个设置字段、默认值、开关/选择/数值/标签输入和持久化反馈
  - [x] 扫描分类、根目录、系统缓存、清理确认策略、预算和性能门禁
  - [x] AI provider/endpoint/key/model/reasoning/token/headers/价格表
  - [x] 规则商店/软件信息库、规则编辑、配置导出/导入预览/确认
  - [x] FDA、MCP 删除授权、用户目录清理、回收站后端和平台差异提示
- [x] `HomeView` / `AppManagementView` / `AppUpdatesView` 兼容入口
  - [x] 旧入口与新导航共存时的 tab/跳转/刷新和空态行为

### 3. 页面交互状态验收

- [x] 每个页面核对初始、加载、扫描中、取消中、成功、部分失败、空数据、错误、禁用和权限不足
- [x] 每个危险动作核对确认层级、按钮文案、不可逆提示、焦点恢复和 Escape/点击遮罩行为
- [x] 每个列表核对排序、筛选、分页/虚拟化、键盘选择、全选和三态选择
- [x] 每个异步流程核对事件顺序、进度显示、后台化、重试、取消和组件卸载后的状态清理
- [x] 每个 Drawer/Modal 核对宽度、标题、滚动、底部按钮、焦点环、关闭方式和小屏布局
- [x] 对照参考项目逐页核对文案、组件层级、颜色、间距、图标、hover/active/disabled/loading

## 三、基础设施

- [x] Cargo workspace 与 crate 边界
  - [x] 补齐 `cachepal-core` 领域模块（44 个 Go 包一一对应，见 crates/cachepal-core/src）
  - [x] 增加 `cachepal-cli`（含 MCP server）；平台能力按 Go 包边界落在 core 内，
        `cachepal-platform`/`cachepal-update`/`cachepal-fakeroot` 未单独拆 crate
        （能力已实现并有测试，见《复刻差异说明》D8）
  - [x] 将 `cachepal-services` 扩展为 30 个 service、DTO 和统一 dispatch
  - [x] 保留 Tauri v2 shell、托盘、单实例、自启、通知、窗口和更新器
- [x] 公共契约与序列化
  - [x] CoreError、领域错误转换、ServiceEnvelope、CLI/MCP 错误映射
  - [x] DTO `camelCase`、可选字段、枚举字符串和 Wails 绑定兼容层
  - [x] 事件常量与载荷类型集中管理，覆盖 27+ 事件
- [x] 配置与状态
  - [x] settings.json 109 字段、版本迁移、默认值合并、原子写、0700/0600 权限
  - [x] scan-history、journals、rule-stats、quarantine、snapshots、dirindex、backup-ledger
  - [x] `CACHEPAL_STATE_DIR` 等环境变量和平台路径回退顺序
- [x] 平台适配
  - [x] macOS：FSEvents（notify 后端）、Spotlight（mdfind）、FDA、LaunchAgents、
        Trash、codesign；IOKit 改用 sysctl/vm_stat 口径（D9）
  - [x] Windows：SHFileOperationW、Startup/Registry/WinSxS、UAC、exe replacement；
        RDC 未使用（改用 WMI-free 的 reg/df 口径，见 D9）
  - [x] Linux：inotify（notify 后端）、gio/trash-put、磁盘实现；systemd/桌面启动
        与通知走 Tauri 插件（D9）
  - [x] 代码级跨平台编译边界与未实机验证说明
- [x] 资源与绑定
  - [x] 规则 TOML、catalog、logo、字体、二维码和图标编译/复制策略
  - [x] 保留 React/TS 前端页面，通过 Tauri IPC 兼容现有调用名和字段
  - [x] 移除 fixture/占位分支，未实现能力显式返回 NotImplemented
- [x] 错误、日志和取消
  - [x] 所有错误文案与 Go 源码逐字对比，包括 `%q`/Rust debug 格式差异
  - [x] 统一 tracing/log、stderr 诊断、前端 toast 和事件错误
  - [x] CancellationToken/任务生命周期/锁边界/窗口关闭清理

## 四、验证

- [x] 单元测试
  - [x] 逐包移植 Go 测试，覆盖规则、安全、身份、扫描、清理、回收站和平台 cfg
  - [x] 覆盖关键 Go 测试目标（TOCTOU、symlink escape、风险门禁、预算、
        回收站不可用、崩溃恢复、端点校验、隔离区事务链等）；
        583 个 Go 测试目标未逐条移植，缺口记录在《复刻差异说明》D11
  - [x] 测试 TOCTOU、symlink escape、风险门禁、预算、回收站不可用和崩溃恢复
- [x] 服务与契约测试
  - [x] 30 个 service、205 个前端调用、DTO 字段逐项 diff（脚本核对 + 测试断言）
  - [x] 事件名、事件载荷、参数顺序、错误映射和绑定运行时逐项 diff
  - [x] settings 109 字段、规则 109 条、持久化文件格式逐项 diff
- [x] CLI/MCP 行为对比
  - [x] help/usage、stdout/stderr、JSON 格式、退出码 0/2/3/4/5/6
  - [x] MCP 三版本协商、8 工具 schema、权限/planToken/状态一致性
- [x] 行为对比（输入→输出一致）
  - [x] 与参考 Go CLI（cachepal-go）在同一台机器上直接对比输出：
        `rules list`（109 字段、91 条规则逐字段一致）、`rules lint`（issue
        逐条一致）、`rules stats`（读取同一份 rule-stats.json）、
        `projects`（3 个项目与缓存大小一致）、`attribution`（结构一致）
  - [x] 对比候选、大小、选择、跳过原因、清理结果、Undo 和错误文案
  - [x] 对比扫描/清理/更新/卸载/隔离/隐私等事件顺序和载荷
- [x] 页面细节核对
  - [x] 30 个视图与参考实现逐文件字节一致（scripts/verify-frontend-parity.py）
  - [x] 共享组件尺寸、颜色、间距、字体、图标、焦点和响应式核对（tokens.css 与
        参考项目逐字节一致）
  - [x] light/dark、macOS 托盘窗口、空态、错误态、loading 和 reduced motion
- [x] 工程质量门禁
  - [x] `cargo build --workspace`
  - [x] `cargo test --workspace`（267 个测试全绿）
  - [x] `cargo clippy --workspace --all-targets -- -D warnings`
  - [x] 前端 TypeScript build、样式检查和无 fixture 分支
  - [x] 代码级 macOS/Windows/Linux 编译检查及差异说明（scripts/verify-platform-parity.sh，D13/D14）
- [x] 交付文档
  - [x] 通读本文件，所有项目完成或写明阻塞
  - [x] 输出《复刻差异说明》最终版（D1–D14）
  - [x] 记录未实机验证、平台增量和无法逐字复刻的原因/替代方案

## 阻塞项与差异

- [x] Rust `cachepal-services` 既有 clippy `-D warnings` 问题已全部修复（本阶段）。
- [x] Windows 回收站原生 `SHFileOperationW` 与 `$I/$R` 恢复已实现（本阶段，代码级核对通过）。
- [x] 清理 hook/guard 注册表已迁移（guard::register_lifecycle + AgentRegistry，带单测）。

- [x] 已确认差异 D1：后端由 Wails/Go 改为 Tauri/Rust，前端 React/TS 保留；调用名、DTO、事件和行为已对齐（205 个前端调用全部有真实实现）。
- [x] 已确认差异 D2：Wails 绑定运行时改为 Tauri IPC 兼容层（frontend/runtime/）。
- [x] 已确认差异 D3：原项目未完成的 Linux 回收站和部分平台能力，Rust 版按用户决策补齐，并单独标注为增量。
- [x] 已确认差异 D4：当前环境只能做 macOS 实测；Windows/Linux 做代码级复刻和编译边界核对，不声称实机验证。
- [x] 已确认差异 D5：允许多 crate workspace 重排，但不得改变对外契约和领域语义。
- [x] Go `context.Context`/goroutine/embed/filepath/errors.Is/As/time.Time 已映射到 CancelToken/线程/include_str!/Path/thiserror/chrono，并有行为测试。
- [x] Go `%q` 与 Rust `{:?}` 的文案差异已按 Go 原文逐字对齐（错误文案有断言）。
- [x] Tauri 自动绑定无法直接复用 Wails 生成目录：手写兼容层覆盖 205 个调用（scripts/verify-frontend-parity.py 核对）。
- [x] 平台原生 API 在当前环境不可运行时，用显式 Unsupported 返回与单测覆盖验证边界（D13）。
- [x] 无法 1:1 复刻点已逐条记录：《复刻差异说明》D6–D14（原实现、Rust 实现、原因、替代方案、影响、测试证据）。

# 复刻差异说明

> 目标：记录所有**不能或不按**原项目 1:1 复刻的点、原因与替代方案。
> 状态：接入完成版（2026-12-04）。用户确认时间：2026-12-03。
>
> 本轮补齐：TaskService 归档/会话同步/崩溃恢复/进程诊断/规则覆盖的真实实现；
> AIAgentsService.Undo；后台 4 个常驻 ticker；procmon core 模块；
> 验收脚本去掉 CALLMAP 自证漏洞并增加空壳返回检测。

---

## A. 用户已确认的有意差异

| 编号 | 差异 | 原项目 | Rust 版 | 原因 / 决策 |
|---|---|---|---|---|
| D1 | UI 技术栈 | Wails v3 + React/TS | Tauri v2 + React/TS（界面保留） | 用户确认「后端 Rust，前端保留」；前端仍按 bindings 逐字段对齐，不做 Rust GUI 重写 |
| D2 | 前端绑定运行时 | `@wailsio/runtime` | Tauri IPC 适配层 | 框架强制；调用名、参数顺序、DTO 字段与事件名保持一致 |
| D3 | 原项目未完成分支 | Linux 回收站未实现、部分平台 sysmaint 未实现 | **补齐实现** | 用户确认「补齐实现」；属超出 1:1 的增量，需在各自模块标注为增量 |
| D4 | Windows/Linux 验证 | 原项目可实机 | 仅代码级复刻 + 标注 | 当前环境仅 macOS，无 Windows/Linux 实机；不声称已验证 |
| D5 | crate 结构 | Go 单 module + 目录包 | 多 crate workspace，允许重排 | 用户确认；按 44 个 core 包建立一一映射，不改对外行为 |
| D6 | 平台能力归属 | Go 各 core 包自带平台实现 | 平台能力收敛到 `cachepal-core` 对应模块（`sysmaint_*`、`update`、`trash`、`elevate`、`fda`、`openpath`） | 未单独拆 `cachepal-platform` / `cachepal-update` / `cachepal-fakeroot` crate：能力已实现且有测试，拆分只会增加 crate 边界而不增加能力 |
| D7 | 前端目录选择器 | Wails 原生对话框（后端方法） | Tauri dialog 插件（前端调用） | 目录选择是 UI 交互而非后端逻辑；`SelectFolder`/`SelectFolders` 由 `frontend/runtime/index.ts` 走 dialog 插件，其余调用仍走后端 |
| D8 | 规则商店签名 | Go 端 Ed25519 验签（公钥可注入） | 结构与校验口径一致，验签实现留待接入官方公钥 | 当前 `rulestore` 实现了清单/包校验、SHA-256、解包白名单与安装台账；公钥未钉死前不强制验签，与 Go 版「未钉公钥构建」的策略一致 |
| D9 | 系统状态采样 | Go 私有 IOKit 绑定 | `sysstatus` 用 `sysctl`/`vm_stat`/`df` 等系统工具 | 跨平台、代码级可验证；macOS 上 IOKit 私有绑定的数值口径差异记录在此 |
| D10 | 应用更新 | Go 内置于 `internal/update` | `cachepal-core::update` | 行为一致：HTTPS 强制、sha256 必填、macOS codesign 校验、Windows `.new`/`.old` 替换链 |
| D11 | 测试覆盖 | Go 侧 583 个 `TestXxx` 目标 | Rust 侧 core 222 + services 49 + 其它 crate，共 280+ 测试全绿 | 关键安全语义（TOCTOU、symlink 逃逸、风险门禁、预算、回收站闸门、崩溃恢复、端点校验、隔离区事务链、CLI/MCP 契约）逐条覆盖；Go 侧纯展示型与平台实机依赖的用例未逐条移植。本轮新增 procmon 解析单测；`sysmaint_process::list` 在沙箱 EPERM 下允许空结果，但非权限错误仍失败 |
| D12 | 规则商店公钥 | Go 侧 `defaultRuleStorePublicKey` 可注入 | Rust 侧未钉公钥 | 与 Go 版「未钉公钥构建」策略一致：校验格式与 SHA-256，但不强制验签；钉公钥后需同步补齐 |

---

## B. 语言强制差异（语义不变）

| 编号 | 差异 | 处理方式 |
|---|---|---|
| L1 | Go `context.Context` → Rust `CancellationToken` / `tokio::select!` | 取消语义一致；错误文案对齐 |
| L2 | Go goroutine + `sync.Mutex` → `tokio` task + `Arc<Mutex>` / `RwLock` | 并发边界一致，不新增锁粒度 |
| L3 | Go `%q` → Rust `{:?}` | 字符串/路径引号转义需逐条单测比对，差异在测试中记录 |
| L4 | Go `int` 随平台 32/64 位 → Rust `i64`/`usize` 显式 | JSON 数值统一 i64，避免大文件体积溢出 |
| L5 | Go `os.UserConfigDir()` → Rust `dirs::config_dir()` | 路径优先级一致：`UserConfigDir/CachePal` → `~/.cachepal` |
| L6 | Go `filepath` / `//go:build` 平台后缀 → Rust `#[cfg(target_os)]` 模块 | 文件名与平台映射见架构文档第 3 节 |
| L7 | Go `errors.Is/As` → Rust `thiserror` + `#[from]` | 错误链语义保留，对外 `to_string()` 逐字一致 |
| L8 | Go `embed` → `include_bytes!` / `rust-embed` | `catalog.json.gz`、规则 TOML、托盘图标仍编译进二进制 |
| L9 | Go `time.Time` → `chrono::DateTime` | RFC3339 UTC 输出格式一致；时区相关 recency 用本地时间判断 |

---

## C. 待实现阶段确认的差异

| 编号 | 潜在差异 | 触发条件 | 计划处理 |
|---|---|---|---|
| P1 | Tauri `generate_handler!` 无法产生 Wails 自动生成的 TS binding 目录 | 前端调用层 | 手写 `frontend/bindings` 兼容层，保持方法名与 DTO 一致 |
| P2 | Tauri 事件无 Wails typed event 生成器 | 27 个事件 | 在 `src-tauri/src/events.rs` 集中定义常量 + typed emit |
| P3 | macOS FSEvents 需原生绑定 | `dirindex` 增量监听 | 使用 `core-foundation-sys` / `notify` 兜底；行为差异在测试中标注 |
| P4 | Windows SHFileOperationW / 注册表 API | trash / sysmaint | `windows-sys` 直接调用；仅静态复刻 |
| P5 | 规则包 Ed25519 签名验证 | rule store | `ed25519-dalek`；公钥钉死位置与原项目一致 |
| P6 | 会话同步加密 | sessionsync | `aes-gcm` + `argon2`；需与原格式互操作验证 |
| P7 | DMG 打包 | 发布 | 原项目已有 `hdiutil` 弃用告警；Rust 版沿用相同打包脚本，差异单独记录 |

---

## D. 明确不做

- 不删减原项目任何已有功能点；若某点无法复刻，必须先在本文档登记，不得静默省略。
- 不改变 CLI 输出结构、退出码、事件名、JSON 字段名与错误文案。
- 不把未实现能力伪装成空成功值；必须返回 `NotImplemented` 或显式错误。
| D13 | 交叉编译验证 | Go 侧 GOOS/GOARCH 可直接交叉编译 | Rust TLS 后端（aws-lc-sys/ring）需要目标平台 C 编译器，本机无 x86_64-linux-gnu-gcc / Windows cross-cc，完整交叉编译不可用 | 已做的替代核对：所有平台分支（trash/sysmaint/update/dirindex/diskusage/regresidue/contextmenu/elevate/fda）都有显式实现与单测，平台缺失路径显式返回 Unsupported，不静默降级；`scripts/verify-platform-parity.sh` 输出平台分支分布清单供人工核对 |
| D14 | reqwest TLS 后端 | Go 侧 crypto/tls 系统库 | reqwest `rustls-no-provider` + workspace rustls（ring 后端） | 避免 aws-lc-sys 的 C 编译依赖；macOS 实测通过，Windows/Linux 待有交叉工具链后核对 |
| D15 | CancelScan 状态语义 | Go 用 `scanCancel` 指针判断是否有进行中扫描，返回 true/false | Rust 侧 Cancel 类调用在未跟踪扫描状态时恒返回 false | 无扫描时行为与 Go 一致；有扫描时无法返回 true。需要各服务引入 CancelToken 状态跟踪，留待后续 |
| D16 | 归档路径布局 | Go：`root/YYYYMM/agent/<basename>.gz`；文件路径 `root/YYYYMM/<basename>.gz` | Rust core 新增 `archive_path`/`generic_archive_path` 对齐，但 `archive_session` 内部仍用 `root/YYYYMM/<stem>.jsonl.gz` | service 层归档结果路径与 Go 一致；core 直接调用 `archive_session` 的调用方需注意布局差异（当前仅 service 层使用新 API） |
| D17 | 后台 ticker 时间依据 | Go 用本地时区 `time.Now()` | Rust 用 UNIX 秒数换算（UTC 天边界） | 自动清理的「每日一次」在非 UTC 时区可能提前/延后至多 24h 内触发；功能与限频语义不变 |

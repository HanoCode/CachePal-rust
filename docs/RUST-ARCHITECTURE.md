# Rust 架构设计（第二阶段）

> 目标：在现有 Rust 实现基础上补齐到与原 CachePal 1:1。
> 依据：`docs/FEATURE-SPEC.md`、`docs/API-APPENDIX.md`、`docs/SOURCE-TREE.md`。
> 用户已确认：前端保留 React/TS；未完成分支「补齐实现」；Windows/Linux 代码级复刻并标注；允许重排 crate。

---

## 1. 设计原则

1. **模块一一对应**：原 `internal/core` 44 个顶层包 → `cachepal-core` 44 个同名模块；原 `internal/services` 83 个文件 → `cachepal-services` 按 30 个 service 分组的模块。
2. **领域层不依赖 GUI**：`cachepal-core` 不依赖 Tauri、Wails、tokio-runtime 细节；平台差异通过 trait + `cachepal-platform` 实现注入。
3. **接口逐字对齐**：Wails 风格调用名、参数顺序、DTO JSON 字段、事件名、CLI 输出与错误文案全部按规格复刻。
4. **安全链路不可拆**：policy → safety → hook → guard → trash gate → identity → move 的顺序在 Rust 中保持单一实现。
5. **不做静默降级**：任何未实现能力返回显式 `NotImplemented` 或 `ServiceEnvelope::NotImplemented`，不得用空值伪装成功。

---

## 2. 当前覆盖度盘点

| 层 | 现状 | 差距 |
|---|---|---|
| `cachepal-core` | 6 个模块：`rule` `safety` `scan` `clean` `trash` `diskanalysis`（2,578 行） | 缺 38 个 core 包 |
| `cachepal-services` | 3 个分发文件、94 个调用名（`engine` 51 / `fileanalysis` 28 / `disk` 16），2,165 行 | 目标 205 个绑定方法；其中约 20+ 分支为 `null`/`[]`/`true` 占位 |
| `cachepal-ai` | AI provider + 提示词，229 行 | 缺 explain 四段模板/流式/summary/system analysis |
| `src-tauri` | 系统底座：托盘、单实例、自启、通知、窗口、更新器，1,160 行 | IPC 层仍需按 30 service 展开 |
| CLI / MCP | **未实现** | 15 个顶层命令 + 8 个 MCP 工具全部待建 |
| 测试 | 现有 Rust 测试约 20 项 | 原项目 583 个测试待移植 |

结论：主干（扫描/清理/回收站）可用，但**覆盖面约 1/4**；第二阶段设计以“补齐 38 个 core 包 + 205 个绑定方法 + CLI/MCP”为主。

---

## 3. Workspace 结构

```text
CachePal-Rust/
├── Cargo.toml                       # workspace: 7 members
├── crates/
│   ├── cachepal-core/               # 44 个领域模块（原 internal/core/*）
│   │   └── src/
│   │       ├── lib.rs error.rs contracts.rs
│   │       ├── rule.rs safety.rs identity.rs scan.rs clean.rs trash.rs
│   │       ├── gate.rs guard.rs policy.rs engine.rs state.rs
│   │       ├── diskanalysis/ diskusage/ duplicates/ largefiles/ installer/
│   │       ├── appcatalog/ explain/ archive/ sessions/ sessionsync/
│   │       ├── skills/ aiagent/ aicost/ aimodels/ attribution/
│   │       ├── projects/ gitstate/ quarantine/ refcheck/ extras/ space/
│   │       ├── customcleanup/ dirindex/ procmon/ executil/ elevate/
│   │       ├── fda/ openpath/ rulelint/ rulestats/ fakeroot/
│   │       └── sysmaint/{process,startup,uninstall,regresidue,slim,
│   │                     registry,contextmenu,privacy,optimization,refresh}/
│   ├── cachepal-platform/           # OS 特化实现（实现 core::contracts）
│   │   └── src/
│   │       ├── lib.rs contracts_impl.rs
│   │       ├── macos/{trash,fda,openpath,elevate,procmon,sysstatus,
│   │       │          fsevents,volumes,space,startup,uninstall,atime,ctime,
│   │       │          spotlight,xdev}.rs
│   │       ├── windows/{trash,startup,uninstall,regresidue,slim,registry,
│   │       │           contextmenu,privacy,optimization,procmon,sysstatus,
│   │       │           volumes,space,openpath,elevate,hardlink,atime,ctime}.rs
│   │       └── linux/{trash,startup,uninstall,volumes,space,procmon,
│   │                  inotify,openpath,hardlink,atime,ctime}.rs
│   ├── cachepal-services/           # 30 个 service + DTO + dispatch
│   │   └── src/{lib.rs,dispatch.rs,dto/,task/,diskanalysis/,...}
│   ├── cachepal-ai/                  # AI provider / 请求构造（保留并扩展）
│   ├── cachepal-update/              # 原 internal/update
│   ├── cachepal-cli/                 # 原 internal/cli + internal/mcp
│   └── cachepal-fakeroot/            # 测试工具（原 internal/fakeroot）
├── src-tauri/                        # 薄 IPC + Tauri 插件系统底座
│   └── src/{main.rs,lib.rs,commands.rs,events.rs,system/}
├── frontend/                         # React/TS 保留，逐页对照 bindings
└── docs/
```

依赖方向（单向）：

```text
src-tauri / cachepal-cli ──▶ cachepal-services ──▶ cachepal-core
                                    │                   ▲
                                    └──▶ cachepal-platform ──┘ (实现 core traits)
                                    └──▶ cachepal-ai / cachepal-update
cachepal-fakeroot ──▶ cachepal-core  (仅测试)
```

---

## 4. 44 个 core 包映射

| 原 Go 包 | Rust 模块 | 类型 | 关键复刻点 |
|---|---|---|---|
| `rule` | `core::rule` | 已实现，需补全 | 7 级 Risk Rank/Selectable/DefaultSelected、MergeInto 不降级、Rule 全字段 |
| `rulelint` / `rulestats` | `core::rulelint` / `core::rulestats` | 新建 | lint 判定与 `--strict` 退出 6；命中率排序 |
| `safety` | `core::safety` | 已实现，需补全 | 24h Recency、红线、symlink jail、4 个 NewPolicy 变体 |
| `scan` | `core::scan` | 已实现，需补全 | scope/narrow、children、hardlink 去重、scheduler、adaptive_config、optimizer |
| `identity` | `core::identity` | 新建 | dev/inode/size/ctime，Unix/Windows 差异 |
| `trash` | `core::trash` + `platform` 后端 | 已实现，需补全 | macOS `~/.Trash`、Windows SHFileOperationW、Linux `gio trash` |
| `clean` | `core::clean` | 已实现，需补全 | Executor 闸门顺序、Hook 注册表、Journal 四态 |
| `guard` | `core::guard` | 新建 | Agent 注册表、ps/tasklist、Veto/Start/Stop |
| `gate` | `core::gate` | 新建 | Block/Degrade、CPU/内存/磁盘采样 |
| `policy` | `core::policy` | 新建 | Capability、Budget、AuthorizeAll、sensitive 显式授权 |
| `engine` | `core::engine` | 新建 | 一次性装配 registry/policy/executor/guard |
| `state` | `core::state` | 新建 | 路径解析、私有权限 0700/0600、PendingJournals |
| `dirindex` | `core::dirindex` | 新建 | SchemaVersion 1、24h 缓存、FSEvents/inotify/RDC |
| `diskanalysis` | `core::diskanalysis` | 已实现，需补全 | 会话/快照/Diff/Remainder/浅扫/增量/系统工具 |
| `diskusage` | `core::diskusage` | 新建 | 稀疏/克隆/硬链接、Annotate、JSON/Table |
| `duplicates` | `core::duplicates` | 新建 | 16KiB 采样、4 worker、100k 哈希缓存 |
| `largefiles` | `core::largefiles` | 新建 | 50MiB 硬下限、2000 上限、Spotlight |
| `installer` | `core::installer` | 新建 | 默认根、只读扫描 |
| `customcleanup` | `core::customcleanup` | 新建 | Preferences 校验/规范化/匹配 |
| `extras` | `core::extras` | 新建 | 大文件、相似照片、应用残留、重装保护 |
| `appcatalog` | `core::appcatalog` | 新建 | catalog.json.gz embed、SHA-256、分级匹配 |
| `explain` | `core::explain` + `cachepal-ai` | 新建 | 四段模板、流式 delta、endpoint 5 条校验、system analysis |
| `archive` | `core::archive` | 新建 | Retention/PerAgent/Select/Discover/Verify |
| `sessions` | `core::sessions` | 新建 | Discover/Aggregate/ViewDisclaimer |
| `sessionsync` | `core::sessionsync` | 新建 | AES-GCM/Argon2、Push/Pull、白名单前缀 |
| `skills` | `core::skills` | 新建 | 技能扫描、版本回滚、来源 |
| `aiagent` | `core::aiagent` | 新建 | Agent 注册表 + 扫描 |
| `aicost` / `aimodels` | `core::aicost` / `core::aimodels` | 新建 | 价目表、token 估算、本地模型发现 |
| `attribution` / `space` | `core::attribution` / `core::space` | 新建 | 空间归因账本、卷容量 |
| `projects` / `gitstate` | `core::projects` / `core::gitstate` | 新建 | git 状态→verdict（clean/review/blocked）、Purge |
| `quarantine` | `core::quarantine` | 新建 | Plan/Confirm/Execute/Restore/Purge、manifest v1 |
| `refcheck` | `core::refcheck` | 新建 | 引用检查、项目/配置引用证据 |
| `procmon` | `core::procmon` | 新建 | 进程/端口/僵尸进程、Terminate |
| `executil` | `core::executil` | 新建 | 20s 超时、白名单查找 |
| `elevate` | `core::elevate` + platform | 新建 | AllowedExecutables、Normalize/Validate/ShellQuote |
| `fda` | `core::fda` + platform | 新建 | macOS TCC.db 检测 |
| `openpath` | `core::openpath` + platform | 新建 | Kind 校验 + 平台打开 |
| `fakeroot` | `cachepal-fakeroot` | 新建 | 测试假根目录 |

`sysmaint` 子包（10 个）逐一映射为 `core::sysmaint::{process,startup,uninstall,regresidue,slim,registry,contextmenu,privacy,optimization,refresh}`，平台实现落 `cachepal-platform`。

---

## 5. 服务层映射

`cachepal-services` 按 30 个 service 建模块，共用 `dispatch.rs` 保留原调用名（点号分隔，如 `TaskService.Scan`）：

```rust
pub enum ServiceEnvelope {
    Value { value: serde_json::Value },
    NotImplemented,            // 未实现必须显式，不用空值伪装
    Error { code: String, message: String },
}
```

- 每个 service 的方法签名与 Phase1 附录一致；参数用 `Vec<serde_json::Value>` 解包，保持与原 TS bindings 的顺序。
- DTO 全部 `#[serde(rename_all = "camelCase")]` + 显式 `#[serde(rename)]`，确保 JSON 键逐字匹配。
- 后台 ticker（auto_clean / autoscan / lowdisk_watch / update 24h）作为 `runtime` 模块常驻任务，与 service 解耦。
- 事件通过 `EmitFn` 注入；事件名常量集中在 `src-tauri/src/events.rs`，禁止字面量散落。

---

## 6. CLI 与 MCP

`cachepal-cli` 新建两个二进制目标（同一 crate）：

| 目标 | 入口 | 契约 |
|---|---|---|
| `cachepal` | `src/bin/cachepal.rs` | 15 个顶层命令 + 子命令；clap 派生；stdout 单份缩进 JSON；exit 0/2/3/4/5/6 |
| `cachepal mcp` | `src/mcp/` | stdio JSON-RPC 2.0；8 工具；版本 2024-11-05/2025-03-26/2025-06-18 |

根二进制行为：`src-tauri/src/main.rs` 与 Go `main.go` 一致——仅 `mcp` 参数分流到 MCP server，其余启动 Tauri GUI。

CLI 实现要点：
- usage 文本作为常量逐字保存，测试直接比字符串。
- `--home` / `--scope` 读取同一份 `settings.json`（`core::state`），与 GUI 共享路径解析。
- 退出码由 `CliError` → `exit_code()` 映射，禁止散落 `process::exit`。
- MCP tool schema 以 `serde_json::json!` 常量的形式固化，避免 derive 顺序变化导致文本差异。

---

## 7. 依赖选型

| 用途 | crate | 说明 |
|---|---|---|
| 序列化 | `serde`, `serde_json`, `toml` | 现有；保持 JSON 字段与 TOML tag 一致 |
| 错误 | `thiserror`, `anyhow` | `thiserror` 定义领域错误；`anyhow` 仅用于 CLI/应用启动时聚合 |
| CLI | `clap` (derive) | 逐字保留 help/usage；`--` 与 flag 解析对齐 Go `flag` 行为 |
| 异步/并发 | `tokio` (rt-multi-thread, sync, time, fs, process, io-util)、`rayon` | 扫描/哈希并行，取消用 `CancellationToken` |
| 文件遍历/匹配 | `walkdir`, `ignore`, `globset` | 替代 Go filepath.WalkDir + glob；保留 skip 语义 |
| 时间 | `chrono` | 现有；RFC3339 UTC / 本地时间格式对齐 |
| 哈希/加密 | `sha2`, `hex`, `base64`, `aes-gcm`, `argon2`, `ed25519-dalek` | 更新包/规则包校验、会话同步、签名验证 |
| 压缩/归档 | `flate2`, `tar`, `zip` | catalog.json.gz、会话归档、更新 zip |
| HTTP | `reqwest` (rustls) | 现有；feed / 规则包 / 技能仓库 |
| 系统信息 | `sysinfo` | 进程、CPU、内存、磁盘；平台细项走 platform crate |
| 平台 API | `libc`, `core-foundation-sys`, `windows-sys` | FSEvents/IOKit/SHFileOperationW/注册表 |
| 文件监听 | `notify` | 跨平台 inotify/FSEvents/RDC 兜底 |
| 日志 | `log`, `tauri-plugin-log` | 现有 |
| 测试 | `tempfile`, `assert_cmd`, `predicates` | 移植 Go fakeroot 与 CLI 行为对比 |

> 约束：新增依赖必须先在 `Cargo.lock` 落地并跑 `cargo clippy --workspace --all-targets -- -D warnings`，再进入对应模块实现。

---

## 8. 错误类型体系

### 8.1 领域错误（`cachepal-core::error`）

```rust
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("无效输入: {0}")] InvalidInput(String),
    #[error("未找到: {0}")] NotFound(String),
    #[error("没有权限替换程序所在的文件夹，请到下载页手动下载新版本")] NotWritable,
    #[error("refusing to touch {path:?}: matches deny pattern {pattern:?}")]
    DenyPattern { path: String, pattern: String },
    #[error("refusing to touch {path:?}: symlink and policy disallows")]
    Symlink { path: String },
    #[error("refusing to touch {path:?}: symlinked ancestor escapes root {root:?}")]
    SymlinkEscape { path: String, root: String },
    #[error("refusing to touch protected path {path:?}")]
    Protected { path: String },
    #[error("risk {risk:?} is not selectable; refusing to clean {id}")]
    RiskNotSelectable { risk: String, id: String },
    #[error("risk {risk:?} needs explicit second confirmation; refusing to clean {id}")]
    SecondConfirm { risk: String, id: String },
    #[error("identity changed (inode {from}→{to}): file was replaced")]
    IdentityInode { from: u64, to: u64 },
    #[error("ctime changed: file metadata or content was modified since scan")]
    CtimeChanged,
    #[error("mtime changed: file was modified since scan")]
    MtimeChanged,
    #[error("trash unavailable")]
    TrashUnavailable,
    #[error("veto")] Veto,
    #[error("{0} 正在运行（进程 {1}），请先退出后再清理")]
    AgentRunning(String, String),
    #[error("quarantine: 清单未确认或确认与清单不一致")] NotConfirmed,
    #[error("duplicate rule id")] DuplicateRuleId,
    #[error("rule {index}: {source}")] Rule { index: usize, source: Box<CoreError> },
    #[error("IO 错误: {0}")] Io(String),
    #[error("尚未实现: {0}")] NotImplemented(&'static str),
}
pub type CoreResult<T> = Result<T, CoreError>;
```

规则：
- 所有 `#[error(...)]` 文案直接抄自原项目；Go `%q` 对应 Rust `{:?}`，需在测试中核对转义差异。
- 各领域可定义细粒度错误（`RuleError` / `TrashError` / `UpdateError` / `McpError`），通过 `#[from]` 转换为 `CoreError`。
- 原始 `CoreError::{InvalidInput, Unsupported, Io}` 保留别名兼容现有代码，再逐步替换。

### 8.2 层间映射

| 层 | 错误出口 | 映射 |
|---|---|---|
| core | `CoreError` | 唯一真相源 |
| services | `ServiceEnvelope::Error { code, message }` | `message` = `CoreError.to_string()`；`code` 稳定枚举 |
| CLI | `CliError` + `exit_code()` | 2 参数、3 未知命令、4 IO/引擎、5 无候选、6 lint strict |
| MCP | `toolResult { isError: true, content: [{type:"text", text: err.to_string()}] }` | 协议错误仅用于 JSON-RPC 层 |
| Tauri IPC | `Result<Value, String>` | `String` = `CoreError.to_string()`，保持 bindings 的错误文本 |

---

## 9. 分波实施与验收

| 波次 | 内容 | 验收 |
|---|---|---|
| W0 | workspace 重排 + error.rs + contracts + 依赖落地 | `cargo build --workspace` / `clippy -D warnings` |
| W1 | 补齐 38 个 core 包（先 identity/policy/gate/guard/state，再 fileanalysis，再 sysmaint） | 每包有 Rust 测试；对照 API 附录逐函数签字 |
| W2 | 30 个 service / 205 方法，消除占位返回 | dispatch 全覆盖；DTO 字段逐项 diff bindings |
| W3 | CLI + MCP + update | 命令 help/退出码/JSON 逐字对比；MCP 8 工具 schema 比对 |
| W4 | Tauri IPC 收口 + 事件 + 前端逐页对齐 | 27 事件名与载荷一致；页面无 fixture 分支 |
| W5 | 583 测试移植 + 平台代码静态复核 + 差异说明 | `cargo test --workspace` 全通过；差异清单签字 |

每波结束先汇报，确认后进入下一波。

---

## 10. 已识别风险

1. **320KB API 附录的逐项核对成本**：必须建立脚本化 diff（导出名清单 vs Rust `pub` 清单），不能靠人工肉眼。
2. **Go `%q` 与 Rust `{:?}` 转义差异**：错误文案逐字对比时要单独测试中文/路径/引号场景。
3. **ctime 语义**：macOS/Windows 的 ctime 与 Unix inode 变化语义不同，需保持平台后端独立实现。
4. **TOML 解析差异**：`toml 0.8` 对 `data_type` 向后兼容字段与 Go `go-toml/v2` 行为需逐规则比对 109 条。
5. **平台代码无法实机验证**：Windows/Linux 后端只做代码级 1:1，全部在差异说明标注。
6. **补齐未完成分支**：Linux 回收站等属于有意偏离原项目，必须写入《复刻差异说明》并经用户确认。

# CachePal Rust

CachePal（/Users/bws/code/github/CachePal） 的 Rust/Tauri 实现。当前阶段：完整迁移原前端 UI（侧栏、顶栏、命令面板、全部页面），
Rust 底座提供可替换的服务分派与 AI 接口；业务服务尚未移植，未实现的方法由前端只读 fixture 占位。

/Users/bws/code/github/CachePal/temp 也是一些参考项目

## 启动

```bash
npm install --prefix frontend
npm run tauri:dev
```

仅看 UI（无 Rust 窗口）：

```bash
npm run dev
```

## 结构

| 路径 | 职责 |
| --- | --- |
| `frontend/src` | 从 CachePal 原前端完整复用的 React UI |
| `frontend/bindings` | 原 Wails 生成的 DTO 与调用签名，保持不变 |
| `frontend/runtime` | `@wailsio/runtime` 兼容层：Tauri 传输 + fixture 回退 |
| `src-tauri` | Tauri v2 应用壳、命令注册、窗口与权限配置 |
| `crates/cachepal-core` | 领域类型与安全语义（风险轴/类型轴分离） |
| `crates/cachepal-services` | 服务分派层：真实实现返回 `value`，未移植返回 `notImplemented` |
| `crates/cachepal-ai` | OpenAI-compatible / Ollama 聊天协议底座 |

## 后端接入约定

前端调用号在 `frontend/runtime/callMap.ts` 映射为 `Service.Method` 字符串，
统一经 Tauri 命令 `service_call` 进入 Rust。逐项移植时在
`crates/cachepal-services/src/lib.rs` 的 `dispatch` 中增加同名分支即可，页面无需改动。

AI 命令：`ai_chat`（通用聊天）、`ai_explain`（缓存解释，固定系统提示：只解释不决策）。

## 当前边界

- UI 与导航完整，数据为演示数据；清理、扫描、卸载等后台动作尚未落地。
- 集成测试与打包产物未验证；仅保证 `dev` 链路可启动。

## Vibe Coding 文档

本项目采用 Vibe Coding 方法论进行开发，相关文档：

- [AGENTS.md](AGENTS.md) - AI agents 协作规范
- [CODEGRAPH.md](CODEGRAPH.md) - 代码图谱设计
- [VIBE-CODING.md](VIBE-CODING.md) - Vibe Coding 工作流
- [DEVELOPMENT-WORKFLOW.md](DEVELOPMENT-WORKFLOW.md) - 开发工作流
- [ARCHITECTURE.md](ARCHITECTURE.md) - 架构设计文档

## 快速开始开发

```bash
# 1. 检查开发环境
./scripts/check-environment.sh

# 2. 设置开发环境
./scripts/dev-setup.sh

# 3. 启动开发服务器
npm run tauri:dev
```

## 开发工具

- **代码图谱工具**: `cargo run --bin codegraph -- help`
- **环境检查**: `./scripts/check-environment.sh`
- **开发设置**: `./scripts/dev-setup.sh`
- **配置管理**: 查看 `.vibecoding/config.toml`

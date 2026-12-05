# CachePal-Rust AI Agents 协作规范

## 概述

本文档定义了 CachePal-Rust 项目中 AI agents 的协作模式和职责划分，确保多智能体系统能够高效、一致地工作。

> **⚠️ 动手前必读：先确认代码属于「在役」还是「待迁移参考层」。**
>
> 仓库里并存两套实现，改错地方等于白干：
>
> | 位置 | 状态 |
> |---|---|
> | `crates/cachepal-core`、`crates/cachepal-services`、`src-tauri` | ✅ **在役**，生产路径执行 |
> | `crates/cachepal-legacy-core`（除 `system_resources` / `shared` / `http_client` / `filesystem::metadata` / `applications` 进程控制子模块） | ⚠️ **待迁移参考层**，默认不编译，零引用 |
> | `crates/cachepal-legacy-platform`（除 `system_resources` / `diagnostics` / 进程控制） | ⚠️ **待迁移参考层**，无 feature gate，仍编译但基本零引用 |
>
> **判断依据以依赖图和 feature gate 为准，不要以文档描述为准。** 快速自查：
>
> ```bash
> # 这个符号在生产路径被调用吗？
> grep -rn "cachepal_legacy_core::" src-tauri/src crates/cachepal-services/src --include=*.rs
> # 默认构建会编译它吗？
> grep -rn "cfg(feature = \"migration-reference\")" crates/cachepal-legacy-core/src/lib.rs
> ```
>
> **常见误区**：legacy 层的 `storage/`（重复文件哈希缓存、增量索引、设备感知并行调度）、
> `cleanup/`（7 级 Risk 模型、TOCTOU 校验、Undo）实现精良，但**都不在生产路径运行**。
> 优化它们对用户感知零影响；反之，`cachepal-core` 的实现较简单，却是真正的性能瓶颈所在。
>
> 详见 `ARCHITECTURE.md` 的「在役实现与待迁移参考层」章节。

## Agent 分层架构

### 1. 架构师 Agent
**职责**: 系统级设计与决策
- 定义模块边界和接口
- 制定技术选型和架构模式
- 评估技术债务和重构优先级
- 规划迁移路径和兼容性策略

**上下文**:
- 读取 `ARCHITECTURE.md` 和 `MIGRATION.md`
- 理解原始 Go 项目结构
- 掌握 Rust 生态系统最佳实践

### 2. 领域专家 Agent
**职责**: 业务逻辑实现
- 将 Go 领域逻辑转换为 Rust
- 实现风险分级和安全语义
- 确保 7 级 Risk 模型正确移植
- 维护 TOCTOU 校验和 Undo 机制

**上下文**:
- 专注于 `crates/cachepal-core/` 模块（**在役**）
- 参考 Go 的 `internal/core/` 实现
- 理解 CachePal 的核心清理语义
- ⚠️ legacy 层的 `cachepal-legacy-core/src/cleanup/` 也有完整的 Risk / TOCTOU / Undo
  实现，但**不在生产路径运行**。移植语义时以 legacy 为参照，改代码要落在 core。

### 3. 平台专家 Agent
**职责**: 跨平台适配
- 处理平台特定代码 (macOS/Windows/Linux)
- 实现系统级功能（托盘、通知、自启）
- 管理权限和沙箱限制
- 集成 Tauri 插件体系

**上下文**:
- 专注于 `src-tauri/` 和平台特定模块（**在役**）
- 理解各操作系统的特性和限制
- 掌握 Tauri v2 的最佳实践
- ⚠️ `cachepal-legacy-platform` 约 10 万行平台代码**无 feature gate、仍参与编译**，
  但除 `system_resources` / `diagnostics` / 进程控制外基本零引用。改动前先确认是否在役。

### 4. UI 集成 Agent
**职责**: 前后端集成
- 维护 `frontend/runtime/` 兼容层
- 实现服务调用映射 (`callMap.ts`)
- 确保事件契约一致性
- 处理 DTO 序列化和反序列化

**上下文**:
- 连接前端 React UI 和后端 Rust 服务
- 理解 Wails → Tauri 的迁移要求
- 维护类型安全和错误处理

### 5. 测试和质量 Agent
**职责**: 测试覆盖和质量保证
- 编写单元测试和集成测试
- 执行安全审计和代码审查
- 监控性能和内存使用
- 验证跨平台兼容性

**上下文**:
- 覆盖所有迁移的功能
- 确保与原 Go 版本行为一致
- 验证安全边界和 edge cases

## 协作协议

### 通信格式
```rust
#[derive(Debug, Serialize, Deserialize)]
struct AgentTask {
    task_id: String,
    agent_type: AgentType,
    scope: TaskScope,
    requirements: Vec<String>,
    constraints: Vec<String>,
    expected_output: OutputSpec,
    dependencies: Vec<TaskDependency>,
}
```

### 任务交接检查清单
1. ✅ 输入验证完成
2. ✅ 边界条件处理
3. ✅ 错误处理策略定义
4. ✅ 测试用例规划
5. ✅ 性能考虑记录
6. ✅ 安全审查通过

### 冲突解决
当多个 agents 意见不一致时:
1. 领域专家优先于架构师
2. 安全约束优先于功能需求
3. 向后兼容优先于优化
4. 实际数据优先于理论假设

## 工作流集成

### 开发阶段
```
用户需求 → 架构师(规划) → 领域专家(实现) → 平台专家(适配) → UI集成(连接) → 测试(验证)
```

### 审查阶段
```
提交 PR → 测试Agent(自动检查) → 领域专家(逻辑审查) → 架构师(设计审查) → 平台专家(兼容性审查)
```

### 部署阶段
```
通过CI → 架构师(版本规划) → 平台专家(打包) → 测试Agent(回归测试) → 文档更新
```

## 工具和配置

### 共享工具链
- Rust 1.92+ 稳定工具链
- Tauri v2 框架
- TypeScript 5.x 前端
- Cargo workspaces 管理

### 代码生成模板
```rust
// agents/templates/module_template.rs
pub struct ModuleTemplate {
    pub name: String,
    pub dependencies: Vec<String>,
    pub platform_specific: bool,
    pub safety_required: bool,
}
```

### 监控和指标
- 每个 agent 的任务完成率
- 代码质量评分
- 迁移进度跟踪
- 测试覆盖率指标

## 特殊情况处理

### 技术债务积累
1. 记录技术债务清单
2. 评估影响范围和优先级
3. 规划重构窗口
4. 更新架构文档

### 平台差异冲突
1. 识别无法统一的差异
2. 设计抽象接口
3. 实现平台适配层
4. 更新平台兼容性矩阵

### 性能瓶颈
1. 使用性能分析工具
2. 识别热点代码
3. 优化算法或数据结构
4. 添加性能监控

## 持续改进

### 定期回顾
- 每周 agent 协作效率评估
- 每月架构适应性审查
- 每季度技术债清理

### 知识库更新
- 成功模式记录
- 失败教训归档
- 最佳实践总结
- 工具链升级指南

---

**版本**: 1.0  
**最后更新**: 2026-12-03  
**适用项目**: CachePal-Rust (Rust/Tauri 迁移版)  
**参考文档**: MIGRATION.md, ARCHITECTURE.md
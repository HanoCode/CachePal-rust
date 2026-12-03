# CachePal-Rust 代码图谱设计

## 概述

代码图谱是 CachePal-Rust 项目的核心知识表示系统，它捕获了从 Go 到 Rust 迁移过程中的所有设计决策、架构关系和实现细节。本图谱服务于 AI agents 的协作，确保迁移的一致性和完整性。

## 图谱结构

### 1. 实体类型

```rust
#[derive(Debug, Clone, Serialize)]
enum EntityType {
    // 核心领域实体
    Service,           // 服务 (TaskService, DiskAnalysisService等)
    CoreModule,        // 核心模块 (scan, clean, rule等)
    DomainModel,       // 领域模型 (Rule, Risk, SafetyPolicy等)
    PlatformAdapter,   // 平台适配器 (macOS, Windows, Linux)
    
    // 技术实体
    ApiEndpoint,       // API端点 (205个方法)
    Event,            // 系统事件 (task:scan:progress等)
    Dto,              // 数据传输对象
    Config,           // 配置项
    
    // 迁移实体
    GoSource,         // Go源代码文件
    RustTarget,       // Rust目标文件
    MigrationRule,    // 迁移规则
    CompatibilityLayer, // 兼容层
}
```

### 2. 关系类型

```rust
#[derive(Debug, Clone, Serialize)]
enum RelationType {
    // 结构关系
    Implements,        // 实现接口/协议
    Extends,          // 继承/扩展
    DependsOn,        // 依赖关系
    Composes,         // 组合关系
    
    // 迁移关系
    MigratedFrom,     // 从Go迁移而来
    EquivalentTo,     // 功能等价
    PlatformVariant,  // 平台变体
    AdapterFor,       // 适配目标
    
    // 调用关系
    Calls,           // 方法调用
    Emits,           // 事件发射
    Handles,         // 事件处理
    Validates,       // 数据验证
    
    // 数据流关系
    Produces,        // 产生数据
    Consumes,        // 消费数据
    Transforms,      // 数据转换
}
```

## 核心图谱内容

### 1. 服务映射图谱

| Go 服务 | Rust 模块 | 方法数 | 迁移状态 | 依赖核心模块 |
|---------|----------|--------|----------|-------------|
| TaskService | crates/cachepal-services::task | 38 | 🔄 进行中 | scan, clean, rule, safety |
| DiskAnalysisService | crates/cachepal-services::disk | 16 | 🔄 进行中 | diskanalysis |
| SkillsService | crates/cachepal-services::skills | 14 | ⏳ 待开始 | ai |
| UninstallService | crates/cachepal-services::uninstall | 12 | ⏳ 待开始 | extras |

### 2. 核心模块依赖图谱

```mermaid
graph TD
    rule[rule模块] --> safety[safety模块]
    scan[scan模块] --> rule
    scan --> safety
    clean[clean模块] --> scan
    clean --> trash[trash模块]
    trash --> safety
    
    diskanalysis[diskanalysis模块] --> scan
    duplicates[duplicates模块] --> scan
    largefiles[largefiles模块] --> scan
    
    safety --> platform[(平台适配)]
```

### 3. 风险模型映射

| Go Risk 级别 | Rust 实现 | 安全检查 | 默认选择 |
|-------------|----------|----------|----------|
| RiskSafe | `Risk::Safe` | 基础路径验证 | 默认选中 |
| RiskLow | `Risk::Low` | 用户目录保护 | 默认选中 |
| RiskMedium | `Risk::Medium` | 修改时间检查 | 可选 |
| RiskHigh | `Risk::High` | 人工确认 | 默认不选 |
| RiskCritical | `Risk::Critical` | 多重确认 | 需要显式启用 |
| RiskSystem | `Risk::System` | 提权执行 | 平台特定 |
| RiskDangerous | `Risk::Dangerous` | 强制警告 | 禁用默认 |

### 4. 平台特性矩阵

| 特性 | macOS | Windows | Linux | 实现位置 |
|------|-------|---------|-------|----------|
| 回收站 | `TrashMac` | `TrashWindows` | `TrashOther` | crates/cachepal-core::trash |
| 权限检查 | FDA 检测 | UAC 提权 | Polkit 集成 | src-tauri/src/system/ |
| 系统通知 | `osascript` | Toast 通知 | DBus 通知 | src-tauri/src/system/notify.rs |
| 开机自启 | LaunchAgent | 注册表 | systemd/user | src-tauri/src/system/autostart.rs |

## 图谱构建流程

### 1. 源分析阶段
```rust
// 分析 Go 源代码
struct GoSourceAnalysis {
    package_structure: HashMap<String, Vec<GoFile>>,
    exported_functions: Vec<ExportedFunction>,
    type_definitions: Vec<TypeDefinition>,
    cross_package_calls: Vec<CrossPackageCall>,
    platform_conditionals: Vec<PlatformConditional>,
}
```

### 2. 目标设计阶段
```rust
// 设计 Rust 模块结构
struct RustModuleDesign {
    module_name: String,
    go_source_mapping: Vec<GoToRustMapping>,
    public_api: ApiDesign,
    internal_implementation: ImplementationPlan,
    test_strategy: TestStrategy,
}
```

### 3. 迁移实施阶段
```rust
// 迁移实施跟踪
struct MigrationImplementation {
    rust_module: String,
    implemented_functions: Vec<FunctionStatus>,
    pending_functions: Vec<FunctionStatus>,
    test_coverage: TestCoverage,
    platform_support: PlatformSupportStatus,
}
```

## 图谱查询接口

### 1. 服务发现查询
```sql
-- 查找特定服务的所有相关实体
SELECT * FROM entities 
WHERE entity_type = 'Service' 
AND attributes->>'name' = 'TaskService'

-- 查找服务的方法列表
SELECT * FROM entities 
WHERE entity_type = 'ApiEndpoint' 
AND relations->>'belongsTo' = 'TaskService'
```

### 2. 依赖分析查询
```sql
-- 查找模块的所有依赖
SELECT target.name FROM relations r
JOIN entities source ON r.source_id = source.id
JOIN entities target ON r.target_id = target.id
WHERE source.attributes->>'name' = 'scan'
AND r.relation_type = 'DependsOn'

-- 查找反向依赖
SELECT source.name FROM relations r
JOIN entities source ON r.source_id = source.id
JOIN entities target ON r.target_id = target.id
WHERE target.attributes->>'name' = 'safety'
AND r.relation_type = 'DependsOn'
```

### 3. 迁移状态查询
```sql
-- 查看迁移进度
SELECT 
    service.attributes->>'name' as service_name,
    COUNT(CASE WHEN ep.attributes->>'migration_status' = 'completed' THEN 1 END) as completed,
    COUNT(CASE WHEN ep.attributes->>'migration_status' = 'in_progress' THEN 1 END) as in_progress,
    COUNT(CASE WHEN ep.attributes->>'migration_status' = 'pending' THEN 1 END) as pending,
    COUNT(*) as total
FROM entities service
LEFT JOIN relations r ON service.id = r.source_id AND r.relation_type = 'HasEndpoint'
LEFT JOIN entities ep ON r.target_id = ep.id
WHERE service.entity_type = 'Service'
GROUP BY service.id
```

## 图谱维护策略

### 1. 自动更新机制
- 代码提交时触发图谱更新
- CI/CD 流水线集成图谱验证
- PR 合并时自动刷新依赖关系
- 版本发布时生成图谱快照

### 2. 手动维护检查点
```bash
# 生成当前图谱状态报告
cargo run --bin codegraph -- report --format=json

# 验证图谱完整性
cargo run --bin codegraph -- validate --strict

# 更新特定模块的图谱信息
cargo run --bin codegraph -- update --module=scan
```

### 3. 质量保证
- 图谱与源代码一致性检查
- 迁移完整性验证
- 平台兼容性审计
- 性能影响分析

## 工具集成

### 1. IDE 插件
```typescript
// VS Code 扩展提供图谱导航
interface CodeGraphExtension {
    provideHover(document: TextDocument, position: Position): Hover;
    provideDefinition(document: TextDocument, position: Position): Definition[];
    provideReferences(document: TextDocument, position: Position): Location[];
    showModuleGraph(moduleName: string): void;
}
```

### 2. CLI 工具
```bash
# 安装图谱工具
cargo install --path tools/codegraph

# 基本使用
codegraph query "SELECT * FROM entities WHERE entity_type = 'Service'"
codegraph visualize --module=scan --output=graph.svg
codegraph diff --from=v1.0 --to=HEAD
```

### 3. Web 界面
- 交互式图谱浏览器
- 实时迁移进度仪表板
- 依赖分析工具
- 搜索和导航功能

## 未来扩展

### 1. 智能建议系统
```rust
// 基于图谱的迁移建议
struct MigrationSuggestion {
    priority: PriorityLevel,
    confidence: f32,
    reasoning: String,
    affected_entities: Vec<EntityId>,
    estimated_effort: Duration,
}
```

### 2. 预测性分析
- 迁移复杂度预测
- 性能影响预测
- 测试覆盖率预测
- 平台兼容性预测

### 3. 学习系统
- 从成功迁移中学习模式
- 优化迁移策略
- 自动生成最佳实践
- 改进 agent 协作

---

**版本**: 1.0  
**最后更新**: 2026-12-03  
**维护者**: AI Agents 系统  
**数据源**: MIGRATION.md, 源代码分析, CI/CD 流水线  
**存储**: 项目根目录下的 `.codegraph/` 目录
# AI Agents 任务示例

本文档展示了在 CachePal-Rust 项目中，AI agents 如何协作完成迁移任务的示例。

## 示例任务: 迁移 Scan 模块

### 任务概述
- **目标**: 将 Go 的 `scan` 模块迁移到 Rust
- **原始位置**: `internal/core/scan/`
- **目标位置**: `crates/cachepal-core/src/scan/`
- **复杂度**: 中等 (11个函数，并行扫描，上下文取消)
- **优先级**: 高 (扫描是核心功能)

### 任务分解

#### 1. 架构师 Agent 任务
**输入**: MIGRATION.md §2 中的 scan 模块描述
**输出**: Rust 模块设计文档

```yaml
模块设计:
  名称: scan
  依赖: rule, safety
  平台特定: 否
  并发需求: 高 (需要并行扫描)
  错误处理: 需要上下文取消支持
  测试策略: 单元测试 + 集成测试
  
接口设计:
  Scanner trait:
    - scan(path: &Path) -> Result<ScanResult>
    - scan_with_config(path: &Path, config: ScanConfig) -> Result<ScanResult>
    - cancel(scan_id: ScanId) -> Result<()>
  
数据结构:
  - ScanResult: 包含扫描项目列表和统计信息
  - ScanConfig: 扫描配置 (并发数、深度等)
  - ScanItem: 单个扫描项 (路径、大小、风险等)
```

#### 2. 领域专家 Agent 任务
**输入**: Go 源代码 `internal/core/scan/*.go`
**输出**: Rust 实现代码

```rust
// crates/cachepal-core/src/scan/scanner.rs
pub struct Scanner {
    config: ScanConfig,
    safety_gate: Arc<SafetyGate>,
    rule_engine: Arc<RuleEngine>,
}

impl Scanner {
    pub async fn scan(&self, path: &Path) -> Result<ScanResult> {
        // 1. 验证路径安全性
        self.safety_gate.check_path(path)?;
        
        // 2. 并行扫描目录
        let entries = self.collect_entries_parallel(path).await?;
        
        // 3. 应用规则匹配
        let matched_items = self.apply_rules(&entries).await?;
        
        // 4. 生成结果
        Ok(ScanResult::new(matched_items))
    }
    
    async fn collect_entries_parallel(&self, path: &Path) -> Result<Vec<DirEntry>> {
        use rayon::prelude::*;
        
        let walker = WalkDir::new(path)
            .max_depth(self.config.max_depth)
            .follow_links(false);
        
        let entries: Vec<_> = walker
            .into_iter()
            .par_bridge()
            .filter_map(|entry| entry.ok())
            .collect();
            
        Ok(entries)
    }
}
```

#### 3. 平台专家 Agent 任务
**输入**: 扫描模块的平台特定需求
**输出**: 平台适配层

```rust
// 检查是否需要平台特定的扫描优化
#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    
    pub fn optimize_for_macos(config: &mut ScanConfig) {
        // macOS 特定的扫描优化
        // 例如: Spotlight 集成、扩展属性处理
        config.use_spotlight = true;
        config.include_xattr = true;
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    
    pub fn optimize_for_windows(config: &mut ScanConfig) {
        // Windows 特定的扫描优化
        // 例如: NTFS 流、Alternate Data Streams
        config.scan_ads = true;
    }
}
```

#### 4. UI 集成 Agent 任务
**输入**: 前端调用映射和事件需求
**输出**: Tauri 命令和事件集成

```typescript
// frontend/runtime/callMap.ts
export const callMap = {
    // ... 其他映射
    'scan.StartScan': { service: 'TaskService', method: 'Scan' },
    'scan.ScanCustom': { service: 'TaskService', method: 'ScanCustom' },
    'scan.CancelScan': { service: 'TaskService', method: 'CancelScan' },
    'scan.ScanProgress': { service: 'TaskService', method: 'ScanProgress' },
};

// Rust 命令实现
#[tauri::command]
pub async fn task_service_scan(path: String) -> Result<ScanResult, String> {
    let scanner = Scanner::new();
    scanner.scan(Path::new(&path))
        .await
        .map_err(|e| e.to_string())
}

// 事件系统
pub struct ScanEventEmitter {
    app_handle: AppHandle,
}

impl ScanEventEmitter {
    pub fn emit_progress(&self, task_id: &str, progress: f32, current: &str) {
        let _ = self.app_handle.emit(
            "task:scan:progress",
            ScanProgressEvent {
                task_id: task_id.to_string(),
                progress,
                current: current.to_string(),
            }
        );
    }
}
```

#### 5. 测试 Agent 任务
**输入**: 扫描模块的功能需求
**输出**: 测试套件

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    
    #[tokio::test]
    async fn test_scanner_basic() {
        let temp_dir = tempdir().unwrap();
        
        // 创建测试文件
        let test_file = temp_dir.path().join("test.txt");
        std::fs::write(&test_file, "test content").unwrap();
        
        let scanner = Scanner::new();
        let result = scanner.scan(temp_dir.path()).await.unwrap();
        
        assert_eq!(result.items.len(), 1);
        assert_eq!(result.items[0].path, test_file);
    }
    
    #[tokio::test]
    async fn test_scanner_cancellation() {
        let scanner = Scanner::new();
        let scan_id = scanner.start_scan("/large/directory").await.unwrap();
        
        // 模拟取消
        tokio::time::sleep(Duration::from_millis(100)).await;
        scanner.cancel(scan_id).await.unwrap();
        
        // 验证扫描被取消
        assert!(scanner.is_cancelled(scan_id).await);
    }
    
    #[test]
    #[cfg(target_os = "macos")]
    fn test_macos_specific_scan() {
        // macOS 特定的扫描测试
        // 例如测试 Spotlight 集成
    }
}
```

### 任务协作流程

```
1. 📋 任务创建
   │
2. 🏗️  架构师设计模块结构
   │  └── 输出: 设计文档
   │
3. 🔧 领域专家实现核心逻辑
   │  └── 输出: Rust 代码
   │
4. 🖥️  平台专家添加平台适配
   │  └── 输出: 平台特定代码
   │
5. 🔗 UI 集成专家连接前后端
   │  └── 输出: Tauri 命令 + 事件
   │
6. 🧪 测试专家编写测试套件
   │  └── 输出: 测试代码
   │
7. ✅ 集成测试和代码审查
   │  └── 输出: 质量报告
   │
8. 📊 更新代码图谱
   └── 输出: 更新后的图谱数据
```

### 质量检查清单

每个 agent 完成任务后需要检查：

- [ ] **功能完整性**: 是否覆盖了所有原始功能
- [ ] **错误处理**: 是否妥善处理了所有错误情况
- [ ] **性能考虑**: 是否有性能瓶颈或优化机会
- [ ] **安全性**: 是否满足安全要求
- [ ] **测试覆盖**: 是否有足够的测试用例
- [ ] **文档完整**: 代码注释和文档是否齐全
- [ ] **平台兼容**: 是否在所有目标平台工作
- [ ] **向后兼容**: 是否保持了 API 兼容性

### 成功指标

- **代码质量**: Clippy 检查通过，测试覆盖率 >80%
- **性能表现**: 扫描速度不低于 Go 版本
- **内存使用**: 内存占用合理，无泄漏
- **平台兼容**: 在 macOS/Windows/Linux 上正常工作
- **用户体验**: 前端界面响应正常，事件正确触发

### 知识更新

任务完成后需要更新：

1. **代码图谱**: 添加新的实体和关系
2. **迁移文档**: 更新 MIGRATION.md 中的进度
3. **架构决策**: 记录重要的设计决策
4. **最佳实践**: 总结本次迁移的经验教训
5. **团队知识**: 分享给其他 agents 学习

---

**这个示例展示了**:
- 多 agents 如何协作完成复杂任务
- 每个 agent 的明确职责和输出
- 质量保证和验收标准
- 知识管理和持续改进流程

通过这种结构化的协作方式，CachePal-Rust 项目可以高效、一致地完成从 Go 到 Rust 的迁移。
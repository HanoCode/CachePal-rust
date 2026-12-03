# 开发工作流规范

## 概述

本文档详细描述了 CachePal-Rust 项目的日常开发工作流程，包括代码编写、测试、审查、集成和发布的完整流程。本工作流与 Vibe Coding 方法论紧密结合，支持 AI agents 的高效协作。

## 开发环境设置

### 1. 环境要求
```bash
# 检查开发环境
./scripts/check-environment.sh

# 安装依赖
./scripts/setup-dev.sh

# 验证安装
./scripts/verify-setup.sh
```

### 2. 工具链配置
```toml
# .devcontainer/devcontainer.json
{
    "name": "CachePal-Rust Dev",
    "image": "mcr.microsoft.com/devcontainers/rust:1-1.92-bullseye",
    "features": {
        "ghcr.io/devcontainers/features/node:1": {
            "version": "20"
        },
        "ghcr.io/devcontainers/features/tauri:1": {}
    },
    "customizations": {
        "vscode": {
            "extensions": [
                "rust-lang.rust-analyzer",
                "tauri-apps.tauri-vscode",
                "dbaeumer.vscode-eslint"
            ]
        }
    }
}
```

### 3. 项目初始化
```bash
# 克隆项目
git clone https://github.com/HanoCode/CachePal-Rust.git
cd CachePal-Rust

# 安装前端依赖
npm install --prefix frontend

# 构建开发环境
cargo build
cargo test

# 启动开发服务器
npm run tauri:dev
```

## 日常开发流程

### 1. 任务获取和分配

#### 从代码图谱获取任务
```bash
# 查看待办任务
cargo run --bin codegraph -- tasks --status=pending

# 获取推荐任务（基于你的专长）
cargo run --bin codegraph -- recommend --agent-type=domain

# 领取任务
cargo run --bin codegraph -- claim --task-id=TASK-123 --agent=domain_expert
```

#### 任务类型
1. **功能迁移**: 将特定Go功能迁移到Rust
2. **平台适配**: 实现平台特定功能
3. **测试编写**: 为迁移功能编写测试
4. **bug修复**: 修复发现的问题
5. **性能优化**: 优化现有实现
6. **文档更新**: 更新相关文档

### 2. 代码编写规范

#### Rust 代码风格
```rust
// 模块组织
pub mod scan {
    // 公开API
    pub struct Scanner { /* ... */ }
    pub fn scan(path: &Path) -> Result<ScanResult> { /* ... */ }
    
    // 内部实现
    mod internal {
        pub(crate) fn validate_path(path: &Path) -> bool { /* ... */ }
    }
}

// 错误处理
#[derive(thiserror::Error, Debug)]
pub enum ScanError {
    #[error("path not found: {0}")]
    NotFound(PathBuf),
    
    #[error("permission denied: {0}")]
    PermissionDenied(PathBuf),
    
    #[error("scan cancelled")]
    Cancelled,
}

// 平台特定代码
#[cfg(target_os = "macos")]
mod macos {
    pub fn get_trash_path() -> PathBuf {
        // macOS特定实现
    }
}

#[cfg(target_os = "windows")]
mod windows {
    pub fn get_trash_path() -> PathBuf {
        // Windows特定实现
    }
}
```

#### 前端代码规范
```typescript
// TypeScript类型定义
interface ScanResult {
    id: string;
    path: string;
    size: number;
    risk: RiskLevel;
    selected: boolean;
}

// API调用封装
export async function startScan(path: string): Promise<ScanResult> {
    return invoke<ScanResult>('scan_start', { path });
}

// 错误处理
export class ApiError extends Error {
    constructor(
        public code: string,
        message: string,
        public details?: unknown
    ) {
        super(message);
    }
}
```

### 3. 测试驱动开发

#### 测试策略
```rust
// 单元测试
#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_scan_basic_path() {
        let scanner = Scanner::new();
        let result = scanner.scan(Path::new("/tmp/test"));
        assert!(result.is_ok());
    }
    
    #[test]
    #[should_panic(expected = "not found")]
    fn test_scan_nonexistent_path() {
        // 测试错误情况
    }
}

// 集成测试
#[test]
fn test_scan_and_clean_integration() {
    let scan_result = scan_path("/tmp/test");
    let clean_result = clean_items(&scan_result.items);
    assert_eq!(clean_result.success_count, scan_result.items.len());
}

// 平台特定测试
#[cfg(target_os = "macos")]
#[test]
fn test_macos_trash_integration() {
    // macOS特定测试
}
```

#### 测试运行
```bash
# 运行所有测试
cargo test

# 运行特定模块测试
cargo test --package cachepal-core --lib

# 运行集成测试
cargo test --test integration

# 生成测试覆盖率报告
cargo tarpaulin --out Html
```

### 4. 代码审查流程

#### 自动检查
```bash
# 代码格式化检查
cargo fmt --check

# 代码lint检查
cargo clippy -- -D warnings

# 安全检查
cargo audit

# 性能检查
cargo bench
```

#### PR 提交检查清单
- [ ] 代码符合项目规范
- [ ] 所有测试通过
- [ ] 文档已更新
- [ ] 代码图谱已更新
- [ ] 平台兼容性已验证
- [ ] 性能影响已评估
- [ ] 安全审查已通过

#### 人工审查要点
1. **功能正确性**: 逻辑是否与Go版本一致
2. **错误处理**: 边界情况和错误处理是否完整
3. **性能考虑**: 是否有性能瓶颈
4. **安全审查**: 是否符合安全规范
5. **平台兼容性**: 是否支持所有目标平台

### 5. 持续集成

#### CI/CD 流水线
```yaml
# .github/workflows/ci.yml
name: CI

on: [push, pull_request]

jobs:
  test:
    runs-on: ${{ matrix.os }}
    strategy:
      matrix:
        os: [ubuntu-latest, macos-latest, windows-latest]
    
    steps:
      - uses: actions/checkout@v4
      
      - name: Setup Rust
        uses: dtolnay/rust-toolchain@stable
        
      - name: Setup Node.js
        uses: actions/setup-node@v4
        with:
          node-version: '20'
          
      - name: Install dependencies
        run: npm ci --prefix frontend
        
      - name: Run tests
        run: cargo test --all-features
        
      - name: Run lints
        run: |
          cargo fmt --check
          cargo clippy -- -D warnings
          
      - name: Security audit
        run: cargo audit
        
      - name: Update codegraph
        run: cargo run --bin codegraph -- update --ci
```

## 分支策略

### 1. 分支命名规范
```
feature/  # 新功能开发
bugfix/   # bug修复
platform/ # 平台特定开发
refactor/ # 重构
docs/     # 文档更新
```

### 2. Git 工作流
```bash
# 开始新任务
git checkout main
git pull origin main
git checkout -b feature/migrate-scan-module

# 开发过程中
git add .
git commit -m "feat(scan): implement basic scanning logic"

# 提交前准备
git fetch origin
git rebase origin/main

# 创建PR
git push origin feature/migrate-scan-module
```

### 3. 提交消息规范
```
type(scope): description

[optional body]

[optional footer]

类型:
- feat: 新功能
- fix: bug修复
- docs: 文档更新
- style: 代码格式
- refactor: 重构
- test: 测试相关
- chore: 构建或工具更新
- platform: 平台特定代码

范围:
- scan, clean, rule, safety 等模块名
- macos, windows, linux 等平台
- frontend 前端代码
```

## 发布流程

### 1. 版本管理
```toml
# Cargo.toml
[package]
version = "0.1.0"
```

### 2. 发布检查清单
- [ ] 所有测试通过
- [ ] 文档完整且最新
- [ ] 代码图谱已更新到最新
- [ ] 性能基准测试完成
- [ ] 安全审计通过
- [ ] 平台兼容性验证完成
- [ ] 回滚计划已制定

### 3. 打包和分发
```bash
# 构建所有平台
npm run tauri build

# 验证构建产物
./scripts/verify-builds.sh

# 发布到GitHub Releases
gh release create v0.1.0 ./src-tauri/target/release/bundle/*

# 更新Homebrew formula (macOS)
./scripts/update-homebrew.sh
```

## 监控和调试

### 1. 日志配置
```rust
// 结构化日志
use tracing::{info, error, warn};

#[tracing::instrument]
fn scan_path(path: &Path) -> Result<ScanResult> {
    info!(path = %path.display(), "开始扫描");
    
    // ... 扫描逻辑
    
    if let Err(e) = result {
        error!(error = %e, "扫描失败");
        return Err(e);
    }
    
    info!(items_found = result.items.len(), "扫描完成");
    Ok(result)
}
```

### 2. 性能监控
```rust
// 性能度量
use metrics::{counter, histogram, gauge};

fn process_scan_batch(batch: Vec<Path>) {
    let timer = Instant::now();
    
    counter!("scans.total").increment(1);
    gauge!("scans.active").increment(1.0);
    
    // 处理逻辑
    
    histogram!("scans.duration").record(timer.elapsed());
    gauge!("scans.active").decrement(1.0);
}
```

### 3. 调试工具
```bash
# 启用调试日志
RUST_LOG=debug npm run tauri:dev

# 性能分析
cargo flamegraph --bin cachepal

# 内存检查
cargo +nightly valgrind --tool=memcheck --bin cachepal

# 平台特定调试
# macOS: Instruments
# Windows: WinDbg
# Linux: perf, valgrind
```

## 故障排除

### 常见问题

#### 构建失败
```bash
# 清理构建缓存
cargo clean
rm -rf frontend/node_modules
npm install --prefix frontend

# 检查工具链
rustup update
rustup component add rust-src
```

#### 测试失败
```bash
# 运行单个测试调试
cargo test test_name -- --nocapture

# 启用详细输出
cargo test -- --test-threads=1 -v

# 检查平台特定问题
cargo test --target x86_64-pc-windows-gnu
```

#### 运行时问题
```bash
# 启用详细日志
export RUST_LOG=debug
export TAURI_LOG_LEVEL=debug

# 检查权限
./scripts/check-permissions.sh

# 验证环境
./scripts/verify-environment.sh
```

## 团队协作工具

### 1. 任务看板
```
📋 任务看板链接: https://github.com/HanoCode/CachePal-Rust/projects/1

列:
- 📝 待处理 (Backlog)
- 🎯 进行中 (In Progress)
- 👀 代码审查 (Review)
- ✅ 已完成 (Done)
```

### 2. 文档协作
- **架构决策**: ARCHITECTURE.md
- **迁移跟踪**: MIGRATION.md
- **代码图谱**: CODEGRAPH.md
- **API文档**: frontend/docs/api.md

### 3. 沟通渠道
- **技术讨论**: GitHub Discussions
- **问题报告**: GitHub Issues
- **紧急事务**: Slack/Teams
- **定期会议**: 周会记录在 .meetings/

## 持续改进

### 1. 回顾会议
```markdown
# 每周回顾模板

## 本周完成
- [ ] 任务1
- [ ] 任务2

## 遇到的问题
1. 问题描述
2. 解决过程
3. 经验总结

## 改进建议
1. 流程优化
2. 工具改进
3. 技术提升

## 下周计划
- [ ] 计划任务1
- [ ] 计划任务2
```

### 2. 指标跟踪
```bash
# 生成开发指标报告
./scripts/metrics-report.sh

# 指标包括:
# - 代码迁移进度
# - 测试覆盖率
# - 构建时间
# - 问题解决时间
# - 代码质量评分
```

### 3. 知识管理
- **学习笔记**: docs/learning/
- **最佳实践**: docs/best-practices/
- **工具指南**: docs/tools/
- **故障记录**: docs/troubleshooting/

---

**版本**: 1.0  
**最后更新**: 2026-12-03  
**维护者**: 开发团队  
**适用对象**: 所有项目贡献者和AI agents  
**相关文档**: VIBE-CODING.md, AGENTS.md, CODEGRAPH.md
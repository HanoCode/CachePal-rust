#!/bin/bash

set -e

echo "🚀 设置 CachePal-Rust 开发环境..."

# 运行环境检查
./scripts/check-environment.sh

echo ""
echo "📦 安装依赖..."

# 安装前端依赖
echo "📦 安装前端依赖..."
cd frontend
npm ci
cd ..

# 安装 Rust 依赖
echo "📦 安装 Rust 依赖..."
cargo fetch

# 安装开发工具
echo "📦 安装开发工具..."
cargo install cargo-watch
cargo install cargo-tarpaulin  # 测试覆盖率
cargo install cargo-audit      # 安全审计
cargo install cargo-deny       # 依赖检查
cargo install cargo-edit       # Cargo.toml 编辑

# 设置 Git hooks
echo "📝 设置 Git hooks..."
if [ -d ".git" ]; then
    if [ ! -d ".git/hooks" ]; then
        mkdir -p .git/hooks
    fi
    
    # 创建 pre-commit hook
    cat > .git/hooks/pre-commit << 'EOF'
#!/bin/bash

echo "🔍 运行预提交检查..."

# 运行代码格式化检查
echo "📝 检查代码格式..."
cargo fmt --check

if [ $? -ne 0 ]; then
    echo "❌ 代码格式检查失败"
    echo "运行: cargo fmt"
    exit 1
fi

# 运行 Clippy 检查
echo "🔧 运行 Clippy 检查..."
cargo clippy -- -D warnings

if [ $? -ne 0 ]; then
    echo "❌ Clippy 检查失败"
    exit 1
fi

# 运行测试
echo "🧪 运行单元测试..."
cargo test --lib

if [ $? -ne 0 ]; then
    echo "❌ 单元测试失败"
    exit 1
fi

echo "✅ 预提交检查通过"
EOF
    
    chmod +x .git/hooks/pre-commit
    echo "✅ Git hooks 设置完成"
else
    echo "⚠️  不是 Git 仓库，跳过 Git hooks 设置"
fi

# 初始化代码图谱
echo "🗺️  初始化代码图谱..."
if [ -f "tools/codegraph/Cargo.toml" ]; then
    cargo build --manifest-path tools/codegraph/Cargo.toml
    cargo run --manifest-path tools/codegraph/Cargo.toml -- init --force
else
    echo "⚠️  代码图谱工具未找到，跳过初始化"
fi

# 创建必要的目录
echo "📁 创建必要的目录..."
mkdir -p .codegraph
mkdir -p docs/adr
mkdir -p .meetings
mkdir -p .tmp

# 复制环境变量文件
if [ -f ".env.example" ] && [ ! -f ".env" ]; then
    echo "📋 复制环境变量文件..."
    cp .env.example .env
    echo "⚠️  请编辑 .env 文件配置你的环境"
fi

echo ""
echo "🎉 开发环境设置完成！"
echo ""
echo "接下来可以："
echo "1. 📝 编辑 .env 文件配置环境变量"
echo "2. 🧪 运行完整测试: cargo test"
echo "3. 🚀 启动开发服务器: npm run tauri:dev"
echo "4. 📊 查看代码图谱: cargo run --bin codegraph -- report"
echo ""
echo "开发愉快！✨"
#!/bin/bash

set -e

echo "🔍 检查 CachePal-Rust 开发环境..."

# 检查 Rust 工具链
echo "📦 检查 Rust 工具链..."
if ! command -v rustc &> /dev/null; then
    echo "❌ Rust 未安装"
    echo "请访问 https://rustup.rs/ 安装 Rust"
    exit 1
fi

RUST_VERSION=$(rustc --version | awk '{print $2}')
RUST_VERSION_REQUIRED="1.92.0"
if [ "$(printf '%s\n' "$RUST_VERSION_REQUIRED" "$RUST_VERSION" | sort -V | head -n1)" != "$RUST_VERSION_REQUIRED" ]; then
    echo "❌ Rust 版本需要 >= $RUST_VERSION_REQUIRED，当前版本: $RUST_VERSION"
    echo "运行: rustup update"
    exit 1
fi
echo "✅ Rust $RUST_VERSION"

# 检查 Cargo
if ! command -v cargo &> /dev/null; then
    echo "❌ Cargo 未安装"
    exit 1
fi
echo "✅ Cargo 可用"

# 检查 Node.js
echo "📦 检查 Node.js..."
if ! command -v node &> /dev/null; then
    echo "❌ Node.js 未安装"
    echo "请访问 https://nodejs.org/ 安装 Node.js 20+"
    exit 1
fi

NODE_VERSION=$(node --version | cut -c2-)
NODE_VERSION_REQUIRED="20.0.0"
if [ "$(printf '%s\n' "$NODE_VERSION_REQUIRED" "$NODE_VERSION" | sort -V | head -n1)" != "$NODE_VERSION_REQUIRED" ]; then
    echo "❌ Node.js 版本需要 >= $NODE_VERSION_REQUIRED，当前版本: v$NODE_VERSION"
    exit 1
fi
echo "✅ Node.js v$NODE_VERSION"

# 检查 npm
if ! command -v npm &> /dev/null; then
    echo "❌ npm 未安装"
    exit 1
fi
echo "✅ npm 可用"

# 检查平台特定工具
echo "📦 检查平台特定工具..."
case "$(uname -s)" in
    Darwin)
        echo "🖥️  检测到 macOS"
        
        # 检查 Xcode Command Line Tools
        if ! xcode-select -p &> /dev/null; then
            echo "⚠️  Xcode Command Line Tools 未安装"
            echo "运行: xcode-select --install"
        else
            echo "✅ Xcode Command Line Tools 已安装"
        fi
        
        # 检查 Homebrew (可选)
        if command -v brew &> /dev/null; then
            echo "✅ Homebrew 已安装"
        else
            echo "📌 Homebrew 未安装 (可选)"
        fi
        ;;
    Linux)
        echo "🐧 检测到 Linux"
        
        # 检查基本构建工具
        for tool in gcc g++ make pkg-config; do
            if ! command -v $tool &> /dev/null; then
                echo "⚠️  $tool 未安装"
            else
                echo "✅ $tool 可用"
            fi
        done
        ;;
    MINGW*|MSYS*|CYGWIN*)
        echo "🪟 检测到 Windows"
        
        # 检查 Visual Studio Build Tools
        if [ ! -d "/c/Program Files (x86)/Microsoft Visual Studio" ]; then
            echo "⚠️  Visual Studio Build Tools 未安装"
            echo "请安装 Visual Studio 2022 或更高版本"
        else
            echo "✅ Visual Studio Build Tools 已安装"
        fi
        ;;
    *)
        echo "❓ 未知操作系统: $(uname -s)"
        ;;
esac

# 检查 Tauri CLI
echo "📦 检查 Tauri..."
if ! command -v cargo-tauri &> /dev/null; then
    echo "📌 cargo-tauri 未安装，将自动安装..."
    cargo install tauri-cli
else
    echo "✅ cargo-tauri 已安装"
fi

# 检查项目特定依赖
echo "📦 检查项目依赖..."
if [ ! -f "Cargo.toml" ]; then
    echo "❌ 未在项目根目录运行"
    exit 1
fi

if [ ! -f "frontend/package.json" ]; then
    echo "❌ 前端 package.json 不存在"
    exit 1
fi

echo "✅ 项目结构完整"

# 内存和磁盘检查
echo "💾 检查系统资源..."
FREE_DISK=$(df -h . | awk 'NR==2 {print $4}')
echo "📂 当前目录可用磁盘空间: $FREE_DISK"

TOTAL_MEM=$(free -h | awk 'NR==2 {print $2}')
FREE_MEM=$(free -h | awk 'NR==2 {print $4}')
echo "🧠 内存: $FREE_MEM / $TOTAL_MEM"

echo ""
echo "🎉 环境检查完成！"
echo "可以开始开发 CachePal-Rust 了！"

if [ -f ".env.example" ] && [ ! -f ".env" ]; then
    echo ""
    echo "📝 复制环境变量文件:"
    echo "cp .env.example .env"
    echo "然后编辑 .env 文件配置你的环境"
fi

echo ""
echo "🚀 启动开发服务器:"
echo "npm run tauri:dev"
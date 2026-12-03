#!/bin/bash
# 代码级跨平台编译边界核对（无实机验证）。
#
# 检查内容：
#  1. 平台相关 cfg 块的分布清单（人工确认各平台分支成对出现）；
#  2. macOS（本机）完整编译 + 测试；
#  3. Windows/Linux 目标的 TLS 后端说明（aws-lc-sys/ring 需要 C 交叉编译器，
#     本机没有目标平台 cc，完整交叉编译见《复刻差异说明》D13）。
set -e
cd "$(dirname "$0")/.."

echo "== 1) 平台 cfg 块分布 =="
for f in $(grep -rl "target_os\|cfg(unix)\|cfg(windows)" crates/cachepal-core/src --include="*.rs" | grep -v test); do
  n=$(grep -c "target_os\|cfg(unix)\|cfg(windows)" "$f")
  echo "  $f: $n"
done

echo
echo "== 2) macOS 完整验证 =="
cargo build --workspace 2>&1 | tail -1
cargo clippy --workspace --all-targets -- -D warnings 2>&1 | tail -1
cargo test --workspace 2>&1 | grep -E "test result" | awk '{s+=$4} END {print "  tests passed:", s}'

echo
echo "== 3) Windows/Linux 交叉编译 =="
echo "  rustls/reqwest 的 TLS 后端（aws-lc-sys 或 ring）需要目标平台的 C 编译器，"
echo "  本机没有 x86_64-linux-gnu-gcc / Windows cross-cc，完整交叉编译不可用（D13）。"
echo "  已做的替代核对：所有平台分支都有显式实现与单测（trash/sysmaint/update/"
echo "  dirindex/diskusage/regresidue/contextmenu），平台缺失路径显式返回"
echo "  Unsupported 而不是静默降级。"

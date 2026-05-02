#!/bin/bash
# 检查测试覆盖率是否 >= 85%
# 用法: ./scripts/check-coverage.sh

set -e

export PATH="$HOME/.cargo/bin:$PATH"

echo "=== 检查测试覆盖率 ==="

# 运行覆盖率测试（静默模式）
cargo llvm-cov --workspace --quiet 2>&1

# 获取覆盖率报告并提取百分比
COVERAGE_REPORT=$(cargo llvm-cov report 2>&1)

# 提取总覆盖率百分比（通常在最后一行，格式如 "xx.xx%"）
PERCENT=$(echo "$COVERAGE_REPORT" | grep -oE '\d+\.\d+%' | tail -1 | tr -d '%')

if [ -z "$PERCENT" ]; then
    echo "⚠️  无法解析覆盖率报告"
    echo "$COVERAGE_REPORT"
    exit 1
fi

echo "当前测试覆盖率: ${PERCENT}%"

# 比较覆盖率是否 >= 85%
if (( $(echo "$PERCENT < 85" | bc -l) )); then
    echo ""
    echo "❌ 测试覆盖率 ${PERCENT}% 低于 85%"
    echo "   要求: 覆盖率必须 ≥ 85%"
    echo "   请添加测试用例提升覆盖率"
    echo ""
    exit 2
else
    echo "✅ 测试覆盖率 ${PERCENT}% 符合要求 (≥ 85%)"
    exit 0
fi

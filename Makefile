.PHONY: all check test fmt clippy clean

# 默认目标：运行所有验收检查
all: check test fmt clippy

# AC-1: workspace 编译
check:
	@echo "=== AC-1: workspace 编译检查 ==="
	cargo check --workspace --all-targets

# AC-2: 二进制版本号输出
run:
	@echo "=== AC-2: 二进制版本号输出 ==="
	cargo run -p scode --quiet

# AC-3: 所有 crate 独立 check
check-all:
	@echo "=== AC-3: 所有 crate 独立 check ==="
	cargo check -p scode-core
	cargo check -p scode-config
	cargo check -p scode-i18n
	cargo check -p scode-plugin
	cargo check -p scode-llm
	cargo check -p scode-provider-anthropic
	cargo check -p scode-render
	cargo check -p scode-tui
	cargo check -p scode-cmd
	cargo check -p scode-agent-md

# AC-4: 代码格式检查
fmt:
	@echo "=== AC-4: 代码格式检查 ==="
	cargo fmt --all -- --check

# AC-5: Clippy 检查
clippy:
	@echo "=== AC-5: Clippy 检查 ==="
	cargo clippy --workspace --all-targets -- -D warnings

# AC-6: 测试框架
test:
	@echo "=== AC-6: 测试框架 ==="
	cargo test --workspace

# AC-7: 验证 crate 数量
verify-crates:
	@echo "=== AC-7: 验证 crate 数量 ==="
	@cargo metadata --no-deps --format-version 1 | \
		python3 -c "import sys,json; d=json.load(sys.stdin); ws=[p['name'] for p in d['packages']]; print(f'Total crates: {len(ws)}'); [print(f'  {n}') for n in sorted(ws)]"

# AC-8: 版本号文件
verify-version:
	@echo "=== AC-8: 版本号文件 ==="
	@cat .version

# AC-9: CI 配置语法
verify-ci:
	@echo "=== AC-9: CI 配置语法 ==="
	@python3 -c "import yaml; yaml.safe_load(open('.github/workflows/ci.yml'))" && echo "YAML valid"

# 快速验收（仅编译和格式）
quick: check fmt

# 完整验收
verify: all verify-crates verify-version verify-ci
	@echo "=== 所有验收检查通过 ==="

# 清理
clean:
	cargo clean

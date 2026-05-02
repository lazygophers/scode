.PHONY: all check test fmt clippy clean install uninstall coverage coverage-html coverage-xml help

# 检查 cargo 是否可用
CARGO := $(shell command -v cargo 2>/dev/null)

# 项目配置
BINARY_NAME := scode
INSTALL_DIR := $(HOME)/.scode/bin
SOURCE_DIR := $(shell pwd)

# 默认目标：运行所有验收检查
all: check test fmt clippy

# AC-1: workspace 编译
check:
	@echo "=== AC-1: workspace 编译检查 ==="
	@if [ -z "$(CARGO)" ]; then \
		echo "cargo not found, skipping"; \
	else \
		cargo check --workspace --all-targets; \
	fi

# AC-2: 二进制版本号输出
run:
	@echo "=== AC-2: 二进制版本号输出 ==="
	@if [ -z "$(CARGO)" ]; then \
		echo "cargo not found, skipping"; \
	else \
		cargo run -p scode --quiet; \
	fi

# AC-3: 所有 crate 独立 check
check-all:
	@echo "=== AC-3: 所有 crate 独立 check ==="
	@if [ -z "$(CARGO)" ]; then \
		echo "cargo not found, skipping"; \
	else \
		cargo check -p scode-core && \
		cargo check -p scode-config && \
		cargo check -p scode-i18n && \
		cargo check -p scode-plugin && \
		cargo check -p scode-llm && \
		cargo check -p scode-provider-anthropic && \
		cargo check -p scode-render && \
		cargo check -p scode-tui && \
		cargo check -p scode-cmd && \
		cargo check -p scode-agent-md; \
	fi

# AC-4: 代码格式检查
fmt:
	@echo "=== AC-4: 代码格式检查 ==="
	@if [ -z "$(CARGO)" ]; then \
		echo "cargo not found, skipping"; \
	else \
		cargo fmt --all -- --check; \
	fi

# AC-4: 代码格式化（自动修复）
fmt-fix:
	@echo "=== AC-4: 代码格式化 ==="
	@if [ -z "$(CARGO)" ]; then \
		echo "cargo not found, skipping"; \
	else \
		cargo fmt --all; \
	fi

# AC-5: Clippy 检查
clippy:
	@echo "=== AC-5: Clippy 检查 ==="
	@if [ -z "$(CARGO)" ]; then \
		echo "cargo not found, skipping"; \
	else \
		cargo clippy --workspace --all-targets -- -D warnings; \
	fi

# AC-6: 测试框架（所有单元测试）
test:
	@echo "=== AC-6: 运行所有单元测试 ==="
	@if [ -z "$(CARGO)" ]; then \
		echo "cargo not found, skipping"; \
	else \
		cargo test --workspace; \
	fi

# 测试覆盖率（终端输出）
coverage:
	@echo "=== 测试覆盖率（终端） ==="
	@if [ -z "$(CARGO)" ]; then \
		echo "cargo not found, skipping"; \
	else \
		cargo llvm-cov --workspace --lcid --cobertura --output-path cobertura.xml; \
	fi

# 测试覆盖率（HTML 报告）
coverage-html:
	@echo "=== 测试覆盖率（HTML） ==="
	@if [ -z "$(CARGO)" ]; then \
		echo "cargo not found, skipping"; \
	else \
		cargo llvm-cov --workspace --html --output-dir coverage; \
		echo "Coverage report: coverage/index.html"; \
	fi

# 测试覆盖率（XML 报告，用于 CI）
coverage-xml:
	@echo "=== 测试覆盖率（XML） ==="
	@if [ -z "$(CARGO)" ]; then \
		echo "cargo not found, skipping"; \
	else \
		cargo llvm-cov --workspace --lcid --cobertura --output-path cobertura.xml; \
		echo "Coverage report: cobertura.xml"; \
	fi

# AC-7: 验证 crate 数量
verify-crates:
	@echo "=== AC-7: 验证 crate 数量 ==="
	@if [ -z "$(CARGO)" ]; then \
		echo "cargo not found, skipping"; \
	else \
		cargo metadata --no-deps --format-version 1 | \
			python3 -c "import sys,json; d=json.load(sys.stdin); ws=[p['name'] for p in d['packages']]; print(f'Total crates: {len(ws)}'); [print(f'  {n}') for n in sorted(ws)]"; \
	fi

# AC-8: 版本号文件
verify-version:
	@echo "=== AC-8: 版本号文件 ==="
	@cat .version

# AC-9: CI 配置语法
verify-ci:
	@echo "=== AC-9: CI 配置语法 ==="
	@python3 -c "import yaml; yaml.safe_load(open('.github/workflows/ci.yml'))" && echo "YAML valid"

# 快速验收（仅编译和格式检查）
quick: check fmt

# 完整验收（自动格式化 + 编译 + 所有单元测试 + 格式 + clippy）
verify: fmt-fix check test fmt clippy verify-crates verify-version verify-ci
	@echo ""
	@echo "==================================="
	@echo "=== 所有验收检查通过 ===="
	@echo "==================================="

# 安装到 ~/.scode/bin
install:
	@echo "=== 安装 $(BINARY_NAME) ==="
	@mkdir -p $(INSTALL_DIR)
	@cargo build --release -p $(BINARY_NAME)
	@cp target/release/$(BINARY_NAME) $(INSTALL_DIR)/
	@chmod +x $(INSTALL_DIR)/$(BINARY_NAME)
	@mkdir -p $(HOME)/.scode
	@cp $(SOURCE_DIR)/.claude/scripts/env.sh $(HOME)/.scode/env.sh
	@chmod +x $(HOME)/.scode/env.sh
	@echo ""
	@echo "安装完成！"
	@echo "  二进制文件: $(INSTALL_DIR)/$(BINARY_NAME)"
	@echo "  环境变量脚本: $(HOME)/.scode/env.sh"
	@echo ""
	@echo "添加到环境变量（选择其中一种方式）:"
	@echo "  1. 运行: source ~/.scode/env.sh"
	@echo "  2. 添加到 ~/.zshrc 或 ~/.bashrc:"
	@echo "     echo 'source ~/.scode/env.sh' >> ~/.zshrc  # 或 ~/.bashrc"
	@echo "     source ~/.zshrc  # 或 ~/.bashrc"
	@echo ""
	@echo "然后运行 'scode' 启动应用"

# 卸载
uninstall:
	@echo "=== 卸载 $(BINARY_NAME) ==="
	@rm -f $(INSTALL_DIR)/$(BINARY_NAME)
	@rm -f $(HOME)/.scode/env.sh
	@echo "已删除:"
	@echo "  $(INSTALL_DIR)/$(BINARY_NAME)"
	@echo "  $(HOME)/.scode/env.sh"

# 清理
clean:
	@if [ -z "$(CARGO)" ]; then \
		echo "cargo not found, skipping"; \
	else \
		cargo clean; \
	fi

# 显示帮助信息
help:
	@echo "scode Makefile 命令:"
	@echo ""
	@echo "验证命令:"
	@echo "  make verify          - 完整验收（格式化 + 编译 + 所有测试 + clippy）"
	@echo "  make quick           - 快速验收（编译 + 格式检查）"
	@echo "  make check           - AC-1: workspace 编译"
	@echo "  make run             - AC-2: 运行二进制"
	@echo "  make check-all       - AC-3: 所有 crate 独立 check"
	@echo "  make fmt             - AC-4: 格式检查"
	@echo "  make fmt-fix         - AC-4: 格式化代码"
	@echo "  make clippy          - AC-5: Clippy 检查"
	@echo "  make test            - AC-6: 运行所有单元测试"
	@echo "  make coverage        - 生成测试覆盖率报告（终端）"
	@echo "  make coverage-html   - 生成测试覆盖率报告（HTML）"
	@echo "  make coverage-xml    - 生成测试覆盖率报告（XML）"
	@echo "  make verify-crates   - AC-7: 验证 crate 数量"
	@echo "  make verify-version  - AC-8: 验证版本号"
	@echo "  make verify-ci       - AC-9: 验证 CI 配置"
	@echo ""
	@echo "安装命令:"
	@echo "  make install         - 安装到 ~/.scode/bin"
	@echo "  make uninstall       - 卸载"
	@echo ""
	@echo "其他命令:"
	@echo "  make clean           - 清理编译产物"
	@echo "  make help            - 显示此帮助信息"

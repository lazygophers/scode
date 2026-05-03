.PHONY: verify check test clippy clean install uninstall test-acceptance

INSTALL_DIR = $(HOME)/.scode/bin

verify: check test clippy

check:
	cargo check --workspace

test:
	SKIP_ACCEPTANCE_CARGO_TESTS=1 cargo test --workspace --lib --bins -- --test-threads=1

test-acceptance:
	cargo test --workspace --test acceptance

test-unit:
	SKIP_ACCEPTANCE_CARGO_TESTS=1 cargo test --workspace --lib --bins

clippy:
	cargo clippy --workspace -- -D warnings

clean:
	cargo clean

install:
	@mkdir -p $(INSTALL_DIR)
	cargo install --path crates/scode --root $(INSTALL_DIR)/.. --force
	@if ! grep -q '$(INSTALL_DIR)' $(HOME)/.zshrc 2>/dev/null; then \
		echo '' >> $(HOME)/.zshrc && \
		echo '# scode' >> $(HOME)/.zshrc && \
		echo 'export PATH="$(INSTALL_DIR):$$PATH"' >> $(HOME)/.zshrc; \
		echo "Added to PATH in ~/.zshrc"; \
		else \
			echo "PATH already configured in ~/.zshrc"; \
		fi
	@echo "Installed to $(INSTALL_DIR)/scode"

uninstall:
	@rm -f $(INSTALL_DIR)/scode
	@echo "Uninstalled from $(INSTALL_DIR)/scode"

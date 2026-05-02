.PHONY: verify check test clippy clean install uninstall

INSTALL_DIR = $(HOME)/.scode/bin

verify: check test clippy

check:
	cargo check --workspace

test:
	cargo test --workspace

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

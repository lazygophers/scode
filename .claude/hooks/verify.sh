#!/bin/bash
# 仅在 cargo 存在时运行验收测试

if ! command -v cargo &> /dev/null; then
  echo "cargo not found, skipping verification"
  exit 0
fi

cd "$CLAUDE_PROJECT_DIR"
make verify

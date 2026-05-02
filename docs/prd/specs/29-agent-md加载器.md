# 29-agent.md 加载器

## 元信息
- 依赖: [01-项目脚手架, 02-错误与日志]
- 产出:
  - `crates/scode-agent-md/Cargo.toml`（修改，添加 tracing 依赖）
  - `crates/scode-agent-md/src/lib.rs`（修改）
  - `crates/scode-agent-md/src/loader.rs`（新建）
- 预计代码行数: ~180
- 验收命令: `cargo test -p scode-agent-md`

## 目标
实现 `agent.md` 文件加载器。从指定目录开始向上逐级查找 `agent.md` 文件，找到后读取内容返回 `AgentMd` 结构体，供 `ContextAssembler`（spec 11）注入 system prompt。

## 约束
- MUST: `AgentMd` 实现 `Debug, Clone`
- MUST: `AgentMdLoader` 实现 `Debug`
- MUST: 从 `start_dir` 开始逐级向上查找 `agent.md`，找到第一个即停止
- MUST: 查找到文件系统根目录仍未找到时返回 `Ok(None)`
- MUST: 文件存在但读取失败时返回 `Err`（不静默忽略）
- MUST: 文件编码必须是 UTF-8，非 UTF-8 返回 `ScodeError::IoError`
- MUST: 文件 > 100KB 时输出 `warn!` 日志但继续加载
- MUST: 文件 > 1MB 时返回 `ScodeError::ConfigError`
- MUST: 不对 Markdown 内容做任何解析/转换，原样返回
- MUST NOT: 不引入本 spec 未列出的外部依赖
- 只修改以下文件: `crates/scode-agent-md/Cargo.toml`, `crates/scode-agent-md/src/lib.rs`, `crates/scode-agent-md/src/loader.rs`

## 前置知识

02-错误与日志 产出了 `ScodeError` 和 `Result<T>`:

```rust
#[derive(Debug, Error)]
pub enum ScodeError {
    #[error("io error: {message} (path: {path:?})")]
    IoError {
        message: String,
        path: Option<PathBuf>,
        #[source]
        source: Option<std::io::Error>,
    },
    #[error("config error: {message}")]
    ConfigError {
        message: String,
        #[source]
        source: Option<Box<dyn std::error::Error + Send + Sync>>,
    },
    // ...
}

pub type Result<T> = std::result::Result<T, ScodeError>;
```

01-项目脚手架 产出了 `crates/scode-agent-md/` 骨架:

```
crates/scode-agent-md/
├── Cargo.toml
└── src/
    └── lib.rs     // 当前仅 pub fn placeholder() {}
```

11-上下文组装 中 `ContextAssembler` 使用 `agent_md_content: Option<String>`，本 loader 提供该字符串:

```rust
pub struct ContextAssembler {
    base_system_prompt: Option<String>,
    agent_md_content: Option<String>,   // <-- 由本 loader 提供
    extra_system_parts: Vec<String>,
}
```

## 文件清单

| 文件 | 操作 | 说明 |
|------|------|------|
| `crates/scode-agent-md/Cargo.toml` | 修改 | 添加 scode-core、tracing 依赖 |
| `crates/scode-agent-md/src/loader.rs` | 新建 | `AgentMdLoader`、`AgentMd` |
| `crates/scode-agent-md/src/lib.rs` | 修改 | 导出 loader 模块 |

## 数据结构

```rust
// crates/scode-agent-md/src/loader.rs

use std::path::PathBuf;

/// agent.md 文件加载结果
#[derive(Debug, Clone)]
pub struct AgentMd {
    /// agent.md 文件的绝对路径
    pub path: PathBuf,
    /// 文件的原始内容（UTF-8 字符串，不做任何解析）
    pub content: String,
}
```

## 函数签名

### loader.rs

```rust
/// agent.md 文件名常量
const AGENT_MD_FILENAME: &str = "agent.md";

/// 文件大小警告阈值: 100KB
const SIZE_WARN_THRESHOLD: u64 = 100 * 1024;

/// 文件大小上限: 1MB
const SIZE_ERROR_THRESHOLD: u64 = 1024 * 1024;

/// agent.md 文件加载器
#[derive(Debug)]
pub struct AgentMdLoader;

impl AgentMdLoader {
    /// 从 start_dir 开始向上查找 agent.md 文件。
    ///
    /// 查找逻辑:
    /// 1. 检查 start_dir/agent.md 是否存在
    /// 2. 不存在则检查 start_dir/../agent.md
    /// 3. 重复直到文件系统根目录
    /// 4. 找到返回 Some(PathBuf)，未找到返回 None
    pub fn find(start_dir: &Path) -> Option<PathBuf>;

    /// 从 start_dir 开始查找并加载 agent.md。
    ///
    /// 返回值:
    /// - Ok(Some(AgentMd)) — 找到并成功读取
    /// - Ok(None) — 未找到 agent.md
    /// - Err — 找到但读取失败（IO 错误、非 UTF-8、文件过大）
    pub fn load(start_dir: &Path) -> Result<Option<AgentMd>>;

    /// 从指定路径加载 agent.md（不执行查找）。
    ///
    /// 行为:
    /// - 检查文件大小: > 1MB 返回 ConfigError
    /// - 检查文件大小: > 100KB 输出 warn! 日志
    /// - 读取文件内容（UTF-8）
    /// - 读取失败返回 IoError
    pub fn load_from(path: &Path) -> Result<AgentMd>;
}
```

## 实现步骤

### 步骤 1: 修改 Cargo.toml 添加依赖

- 文件: `crates/scode-agent-md/Cargo.toml`
- 修改: 添加依赖

```toml
[package]
name = "scode-agent-md"
version.workspace = true
edition.workspace = true

[dependencies]
scode-core = { path = "../scode-core" }
tracing = { workspace = true }
```

- 预期结果: `cargo check -p scode-agent-md` 通过

### 步骤 2: 创建 loader.rs

- 文件: `crates/scode-agent-md/src/loader.rs`（新建）
- 内容:

```rust
use std::fs;
use std::path::{Path, PathBuf};

use scode_core::{Result, ScodeError};
use tracing::warn;

/// agent.md 文件加载结果
#[derive(Debug, Clone)]
pub struct AgentMd {
    /// agent.md 文件的绝对路径
    pub path: PathBuf,
    /// 文件的原始内容（UTF-8 字符串）
    pub content: String,
}

/// agent.md 文件名常量
const AGENT_MD_FILENAME: &str = "agent.md";

/// 文件大小警告阈值: 100KB
const SIZE_WARN_THRESHOLD: u64 = 100 * 1024;

/// 文件大小上限: 1MB
const SIZE_ERROR_THRESHOLD: u64 = 1024 * 1024;

/// agent.md 文件加载器
#[derive(Debug)]
pub struct AgentMdLoader;

impl AgentMdLoader {
    /// 从 start_dir 开始向上查找 agent.md 文件。
    ///
    /// 查找逻辑:
    /// 1. 检查 start_dir/agent.md 是否存在
    /// 2. 不存在则向上一级目录查找
    /// 3. 直到文件系统根目录
    /// 4. 找到第一个即返回 Some(PathBuf)
    /// 5. 都没找到返回 None
    pub fn find(start_dir: &Path) -> Option<PathBuf> {
        let mut current = start_dir.to_path_buf();
        loop {
            let candidate = current.join(AGENT_MD_FILENAME);
            if candidate.is_file() {
                return Some(candidate);
            }
            if !current.pop() {
                // 已到文件系统根目录
                return None;
            }
        }
    }

    /// 从 start_dir 开始查找并加载 agent.md。
    ///
    /// - Ok(Some(AgentMd)) — 找到并成功读取
    /// - Ok(None) — 未找到 agent.md
    /// - Err — 找到但读取失败
    pub fn load(start_dir: &Path) -> Result<Option<AgentMd>> {
        match Self::find(start_dir) {
            Some(path) => {
                let agent_md = Self::load_from(&path)?;
                Ok(Some(agent_md))
            }
            None => Ok(None),
        }
    }

    /// 从指定路径加载 agent.md（不执行查找）。
    ///
    /// - 文件 > 1MB 返回 ConfigError
    /// - 文件 > 100KB 输出 warn! 日志但继续加载
    /// - 非 UTF-8 返回 IoError
    pub fn load_from(path: &Path) -> Result<AgentMd> {
        // 获取文件元数据检查大小
        let metadata = fs::metadata(path).map_err(|e| ScodeError::IoError {
            message: format!("failed to read agent.md metadata: {}", e),
            path: Some(path.to_path_buf()),
            source: Some(e),
        })?;

        let file_size = metadata.len();

        // 检查文件大小上限
        if file_size > SIZE_ERROR_THRESHOLD {
            return Err(ScodeError::ConfigError {
                message: format!(
                    "agent.md is too large: {} bytes (max {} bytes)",
                    file_size, SIZE_ERROR_THRESHOLD
                ),
                source: None,
            });
        }

        // 检查文件大小警告阈值
        if file_size > SIZE_WARN_THRESHOLD {
            warn!(
                path = %path.display(),
                size_bytes = file_size,
                "agent.md is larger than {}KB, consider reducing its size",
                SIZE_WARN_THRESHOLD / 1024
            );
        }

        // 读取文件内容（UTF-8）
        let content = fs::read_to_string(path).map_err(|e| ScodeError::IoError {
            message: format!("failed to read agent.md: {}", e),
            path: Some(path.to_path_buf()),
            source: Some(e),
        })?;

        // 将路径规范化为绝对路径
        let abs_path = if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()
                .unwrap_or_default()
                .join(path)
        };

        Ok(AgentMd {
            path: abs_path,
            content,
        })
    }
}
```

- 预期结果: 文件创建成功

### 步骤 3: 修改 lib.rs 导出 loader 模块

- 文件: `crates/scode-agent-md/src/lib.rs`
- 内容:

```rust
pub mod loader;

pub use loader::{AgentMd, AgentMdLoader};
```

- 预期结果: `cargo check -p scode-agent-md` 通过

## 测试用例

### 测试 1: 当前目录找到 agent.md
```rust
#[test]
fn test_find_in_current_dir() {
    let dir = tempfile::tempdir().unwrap();
    let agent_md_path = dir.path().join("agent.md");
    fs::write(&agent_md_path, "# Project Rules").unwrap();

    let result = AgentMdLoader::find(dir.path());
    assert!(result.is_some());
    assert_eq!(result.unwrap(), agent_md_path);
}
```

### 测试 2: 父目录找到 agent.md
```rust
#[test]
fn test_find_in_parent_dir() {
    let parent = tempfile::tempdir().unwrap();
    let child = parent.path().join("src");
    fs::create_dir_all(&child).unwrap();
    let agent_md_path = parent.path().join("agent.md");
    fs::write(&agent_md_path, "# Rules").unwrap();

    let result = AgentMdLoader::find(&child);
    assert!(result.is_some());
    assert_eq!(result.unwrap(), agent_md_path);
}
```

### 测试 3: 未找到 agent.md
```rust
#[test]
fn test_find_not_found() {
    let dir = tempfile::tempdir().unwrap();
    // 不创建 agent.md
    let result = AgentMdLoader::find(dir.path());
    assert!(result.is_none());
}
```

### 测试 4: load 成功
```rust
#[test]
fn test_load_success() {
    let dir = tempfile::tempdir().unwrap();
    let content = "# My Project\n\nUse Rust for everything.";
    fs::write(dir.path().join("agent.md"), content).unwrap();

    let result = AgentMdLoader::load(dir.path()).unwrap();
    assert!(result.is_some());
    let agent_md = result.unwrap();
    assert_eq!(agent_md.content, content);
    assert!(agent_md.path.ends_with("agent.md"));
}
```

### 测试 5: load 未找到返回 None
```rust
#[test]
fn test_load_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let result = AgentMdLoader::load(dir.path()).unwrap();
    assert!(result.is_none());
}
```

### 测试 6: load_from 指定路径
```rust
#[test]
fn test_load_from_specific_path() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agent.md");
    let content = "Custom rules here";
    fs::write(&path, content).unwrap();

    let agent_md = AgentMdLoader::load_from(&path).unwrap();
    assert_eq!(agent_md.content, content);
}
```

### 测试 7: 文件不存在时 load_from 返回错误
```rust
#[test]
fn test_load_from_file_not_exist() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agent.md");
    // 不创建文件
    let result = AgentMdLoader::load_from(&path);
    assert!(result.is_err());
}
```

### 测试 8: 文件超过 1MB 返回错误
```rust
#[test]
fn test_load_from_file_too_large() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agent.md");
    // 创建 > 1MB 的文件
    let content = "x".repeat(1024 * 1024 + 1);
    fs::write(&path, &content).unwrap();

    let result = AgentMdLoader::load_from(&path);
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(err.to_string().contains("too large"));
}
```

### 测试 9: 文件 > 100KB 但 <= 1MB 成功加载
```rust
#[test]
fn test_load_from_file_warn_threshold() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agent.md");
    // 创建 > 100KB 但 < 1MB 的文件
    let content = "x".repeat(100 * 1024 + 1);
    fs::write(&path, &content).unwrap();

    // 应该成功加载（warn 日志由 tracing 框架处理）
    let result = AgentMdLoader::load_from(&path);
    assert!(result.is_ok());
    let agent_md = result.unwrap();
    assert_eq!(agent_md.content.len(), 100 * 1024 + 1);
}
```

### 测试 10: 非 UTF-8 文件返回错误
```rust
#[test]
fn test_load_from_non_utf8() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agent.md");
    // 写入非 UTF-8 字节
    let invalid_bytes: Vec<u8> = vec![0xFF, 0xFE, 0x00, 0x01];
    fs::write(&path, &invalid_bytes).unwrap();

    let result = AgentMdLoader::load_from(&path);
    assert!(result.is_err());
}
```

### 测试 11: 空文件正常加载
```rust
#[test]
fn test_load_from_empty_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agent.md");
    fs::write(&path, "").unwrap();

    let agent_md = AgentMdLoader::load_from(&path).unwrap();
    assert!(agent_md.content.is_empty());
}
```

### 测试 12: 内容原样保留（不做解析）
```rust
#[test]
fn test_content_preserved_verbatim() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agent.md");
    let content = "# Title\n\n```rust\nfn main() {}\n```\n\n- item 1\n- item 2\n\n> quote\n";
    fs::write(&path, content).unwrap();

    let agent_md = AgentMdLoader::load_from(&path).unwrap();
    assert_eq!(agent_md.content, content);
}
```

### 测试 13: find 优先找到最近的 agent.md
```rust
#[test]
fn test_find_closest_first() {
    let grandparent = tempfile::tempdir().unwrap();
    let parent = grandparent.path().join("parent");
    let child = parent.join("child");
    fs::create_dir_all(&child).unwrap();

    // 在 grandparent 和 parent 都放 agent.md
    fs::write(grandparent.path().join("agent.md"), "root rules").unwrap();
    fs::write(parent.join("agent.md"), "parent rules").unwrap();

    // 从 child 查找，应找到 parent 的
    let result = AgentMdLoader::find(&child);
    assert!(result.is_some());
    assert_eq!(result.unwrap(), parent.join("agent.md"));
}
```

### 测试 14: load 从子目录找到父目录的 agent.md 并加载
```rust
#[test]
fn test_load_from_child_finds_parent() {
    let parent = tempfile::tempdir().unwrap();
    let child = parent.path().join("src").join("lib");
    fs::create_dir_all(&child).unwrap();

    let content = "# Deep nested project";
    fs::write(parent.path().join("agent.md"), content).unwrap();

    let result = AgentMdLoader::load(&child).unwrap();
    assert!(result.is_some());
    assert_eq!(result.unwrap().content, content);
}
```

## 验收标准

```bash
# 1. 编译通过
cargo check -p scode-agent-md

# 2. 所有测试通过
cargo test -p scode-agent-md
# test result: ok. 14 passed; 0 failed; 0 ignored

# 3. Clippy 无警告
cargo clippy -p scode-agent-md -- -D warnings

# 4. 验证公共 API 导出
# 在任意依赖 scode-agent-md 的 crate 中应能编写:
#   use scode_agent_md::{AgentMd, AgentMdLoader};
#   let result = AgentMdLoader::load(std::path::Path::new("."));
#   let result = AgentMdLoader::find(std::path::Path::new("."));
#   let result = AgentMdLoader::load_from(std::path::Path::new("agent.md"));
```

## 边界与异常

| 场景 | 处理 |
|------|------|
| start_dir 不存在 | `find` 返回 None；`load` 返回 `Ok(None)` |
| start_dir 是文件而非目录 | `find` 从其父目录开始查找 |
| agent.md 是符号链接 | 正常跟随链接读取 |
| agent.md 是目录（同名目录） | `is_file()` 返回 false，跳过继续向上查找 |
| 文件权限不足 | `load_from` 返回 `IoError` |
| 文件大小恰好 100KB | 不触发 warn（阈值是 >100KB） |
| 文件大小恰好 1MB | 不触发 error（阈值是 >1MB） |
| 文件末尾有/无换行 | 原样保留，不做任何处理 |
| Markdown 含非 ASCII 字符（中文、emoji） | 正常加载，UTF-8 支持 |
| 并发读取同一文件 | 无状态 loader，天然安全 |

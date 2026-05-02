// crates/scode-agent-md/src/loader.rs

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    // ── 测试 1: 当前目录找到 agent.md ──

    #[test]
    fn test_find_in_current_dir() {
        let dir = tempfile::tempdir().unwrap();
        let agent_md_path = dir.path().join("agent.md");
        fs::write(&agent_md_path, "# Project Rules").unwrap();

        let result = AgentMdLoader::find(dir.path());
        assert!(result.is_some());
        assert_eq!(result.unwrap(), agent_md_path);
    }

    // ── 测试 2: 父目录找到 agent.md ──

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

    // ── 测试 3: 未找到 agent.md ──

    #[test]
    fn test_find_not_found() {
        let dir = tempfile::tempdir().unwrap();
        // 不创建 agent.md
        let result = AgentMdLoader::find(dir.path());
        assert!(result.is_none());
    }

    // ── 测试 4: load 成功 ──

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

    // ── 测试 5: load 未找到返回 None ──

    #[test]
    fn test_load_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let result = AgentMdLoader::load(dir.path()).unwrap();
        assert!(result.is_none());
    }

    // ── 测试 6: load_from 指定路径 ──

    #[test]
    fn test_load_from_specific_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agent.md");
        let content = "Custom rules here";
        fs::write(&path, content).unwrap();

        let agent_md = AgentMdLoader::load_from(&path).unwrap();
        assert_eq!(agent_md.content, content);
    }

    // ── 测试 7: 文件不存在时 load_from 返回错误 ──

    #[test]
    fn test_load_from_file_not_exist() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agent.md");
        // 不创建文件
        let result = AgentMdLoader::load_from(&path);
        assert!(result.is_err());
    }

    // ── 测试 8: 文件超过 1MB 返回错误 ──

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

    // ── 测试 9: 文件 > 100KB 但 <= 1MB 成功加载 ──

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

    // ── 测试 10: 非 UTF-8 文件返回错误 ──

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

    // ── 测试 11: 空文件正常加载 ──

    #[test]
    fn test_load_from_empty_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agent.md");
        fs::write(&path, "").unwrap();

        let agent_md = AgentMdLoader::load_from(&path).unwrap();
        assert!(agent_md.content.is_empty());
    }

    // ── 测试 12: 内容原样保留（不做解析） ──

    #[test]
    fn test_content_preserved_verbatim() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agent.md");
        let content = "# Title\n\n```rust\nfn main() {}\n```\n\n- item 1\n- item 2\n\n> quote\n";
        fs::write(&path, content).unwrap();

        let agent_md = AgentMdLoader::load_from(&path).unwrap();
        assert_eq!(agent_md.content, content);
    }

    // ── 测试 13: find 优先找到最近的 agent.md ──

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

    // ── 测试 14: load 从子目录找到父目录的 agent.md 并加载 ──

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
}

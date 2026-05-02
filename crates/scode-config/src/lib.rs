//! scode 配置库
//!
//! 提供配置数据模型、YAML 序列化/反序列化、环境变量替换和分层加载能力。

use scode_core::{Result, ScodeError};
use std::fs;
use std::path::Path;

pub mod env;
pub mod loader;
pub mod merge;
pub mod model;

// 重导出核心类型，方便调用方直接使用
pub use loader::{find_project_config, ConfigLoader, ConfigOverrides};
pub use model::{
    ContextConfig, ContextStrategy, GeneralConfig, KeybindingsConfig, LogLevel, PluginConfig,
    ProviderConfig, RetryConfig, ScodeConfig, Theme,
};

/// 将 ScodeConfig 序列化为 YAML 并写入指定文件。
/// 父目录不存在时自动创建。
pub fn save_to_file(config: &ScodeConfig, path: &Path) -> Result<()> {
    // 确保父目录存在
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| ScodeError::IoError {
            message: format!("failed to create config directory: {}", e),
            path: Some(parent.to_path_buf()),
            source: Some(e),
        })?;
    }

    // 序列化为 YAML
    let yaml = serde_yaml::to_string(config).map_err(|e| ScodeError::ConfigError {
        message: format!("failed to serialize config to YAML: {}", e),
        source: Some(Box::new(e)),
    })?;

    // 写入文件
    fs::write(path, yaml.as_bytes()).map_err(|e| ScodeError::IoError {
        message: format!("failed to write config file: {}", e),
        path: Some(path.to_path_buf()),
        source: Some(e),
    })?;

    Ok(())
}

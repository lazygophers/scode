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
    ContextConfig, ContextStrategy, GeneralConfig, KeybindingsConfig, LogLevel, ModelRef,
    PluginConfig, ProviderConfig, RetryConfig, ScodeConfig, Theme,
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_save_to_file_creates_directory() {
        let tmp_dir = std::env::temp_dir().join("scode-test-config");
        let _ = std::fs::remove_dir_all(&tmp_dir);

        let config = ScodeConfig::default();
        let path = tmp_dir.join("subdir").join("config.yaml");

        let result = save_to_file(&config, &path);

        assert!(result.is_ok());
        assert!(path.exists());
        assert!(path.parent().unwrap().exists());

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_save_to_file_writes_valid_yaml() {
        let tmp_dir = std::env::temp_dir().join("scode-test-yaml");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let config = ScodeConfig::default();
        let path = tmp_dir.join("config.yaml");

        save_to_file(&config, &path).unwrap();

        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("general:"));
        assert!(content.contains("default_model:"));
        assert!(content.contains("theme:"));
        assert!(content.contains("language:"));
        assert!(content.contains("log_level:"));

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_save_to_file_error_on_invalid_path() {
        let config = ScodeConfig::default();
        #[cfg(unix)]
        let invalid_path = PathBuf::from("/proc/scode-test-no-write/config.yaml");
        #[cfg(not(unix))]
        let invalid_path = PathBuf::from("Z:\\nonexistent\\drive\\config.yaml");

        let result = save_to_file(&config, &invalid_path);

        assert!(result.is_err());
    }

    #[test]
    fn test_save_to_file_overwrites_existing() {
        let tmp_dir = std::env::temp_dir().join("scode-test-overwrite");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let config = ScodeConfig::default();
        let path = tmp_dir.join("config.yaml");

        // 创建现有文件
        std::fs::write(&path, "old content").unwrap();
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("old content"));

        save_to_file(&config, &path).unwrap();

        let content = std::fs::read_to_string(&path).unwrap();
        assert!(!content.contains("old content"));
        assert!(content.contains("general:"));

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_save_to_file_preserves_config_structure() {
        let tmp_dir = std::env::temp_dir().join("scode-test-structure");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let mut config = ScodeConfig::default();
        config.general.log_level = LogLevel::Debug;
        config.general.theme = Theme::Light;

        let path = tmp_dir.join("config.yaml");
        save_to_file(&config, &path).unwrap();

        // 读取并反序列化验证
        let content = std::fs::read_to_string(&path).unwrap();
        let loaded: ScodeConfig = serde_yaml::from_str(&content).unwrap();

        assert_eq!(loaded.general.log_level, LogLevel::Debug);
        assert_eq!(loaded.general.theme, Theme::Light);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}

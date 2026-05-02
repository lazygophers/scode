//! 配置加载集成测试。

use scode_config::ConfigLoader;
use scode_config::ConfigOverrides;
use scode_tests::write_temp_config;
use tempfile::TempDir;

/// 有效配置文件应正确加载。
#[test]
fn test_load_valid_config() {
    let dir = TempDir::new().unwrap();
    let config_content = r#"
general:
  default_model: claude-sonnet-4-6
  language: en
  log_level: debug
"#;
    let path = write_temp_config(dir.path(), config_content);

    let overrides = ConfigOverrides {
        log_level: None,
        default_model: None,
        language: None,
        theme: None,
        max_tokens: None,
    };

    let config = ConfigLoader::new()
        .with_global_path(Some(path))
        .with_overrides(overrides)
        .load()
        .unwrap();
    assert_eq!(config.general.default_model, "claude-sonnet-4-6");
    assert_eq!(config.general.language, "en");
}

/// CLI override 应覆盖配置文件中的值。
#[test]
fn test_cli_overrides_take_precedence() {
    let dir = TempDir::new().unwrap();
    let config_content = r#"
general:
  default_model: claude-sonnet-4-6
  language: zh-CN
"#;
    let path = write_temp_config(dir.path(), config_content);

    let overrides = ConfigOverrides {
        log_level: Some("warn".to_string()),
        default_model: Some("claude-haiku-4-5".to_string()),
        language: Some("en".to_string()),
        theme: None,
        max_tokens: None,
    };

    let config = ConfigLoader::new()
        .with_global_path(Some(path))
        .with_overrides(overrides)
        .load()
        .unwrap();
    assert_eq!(config.general.default_model, "claude-haiku-4-5");
    assert_eq!(config.general.language, "en");
}

/// 无配置文件时使用默认值。
#[test]
fn test_default_config_when_no_file() {
    let overrides = ConfigOverrides {
        log_level: None,
        default_model: None,
        language: None,
        theme: None,
        max_tokens: None,
    };

    let config = ConfigLoader::new()
        .with_overrides(overrides)
        .load()
        .unwrap();
    // 默认值来自 ScodeConfig::default()
    assert!(!config.general.default_model.is_empty());
    assert!(!config.general.language.is_empty());
}

/// 格式错误的 YAML 应返回错误。
#[test]
fn test_invalid_yaml_returns_error() {
    let dir = TempDir::new().unwrap();
    let config_content = "invalid: yaml: [broken";
    let path = write_temp_config(dir.path(), config_content);

    let overrides = ConfigOverrides {
        log_level: None,
        default_model: None,
        language: None,
        theme: None,
        max_tokens: None,
    };

    let result = ConfigLoader::new()
        .with_global_path(Some(path))
        .with_overrides(overrides)
        .load();
    assert!(result.is_err());
}

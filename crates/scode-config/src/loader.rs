// crates/scode-config/src/loader.rs

use std::path::{Path, PathBuf};

use directories::BaseDirs;
use scode_core::{Result, ScodeError};
use serde_yaml::Value;

use crate::env::{expand_env_vars, expand_env_vars_in_value};
use crate::merge::merge_yaml_values;
use crate::model::ScodeConfig;

/// CLI 参数传入的配置覆盖项。
/// 字段为 Option，None 表示用户未指定该参数（不覆盖）。
#[derive(Debug, Clone, Default)]
pub struct ConfigOverrides {
    pub log_level: Option<String>,
    pub default_model: Option<String>,
    pub language: Option<String>,
    pub theme: Option<String>,
    pub max_tokens: Option<u64>,
}

/// 配置加载器，持有加载路径和 CLI 覆盖项。
#[derive(Debug)]
pub struct ConfigLoader {
    /// 用户全局配置路径，默认 ~/.scode/config.yaml
    global_path: Option<PathBuf>,
    /// 项目级配置路径。None 表示 load 时动态查找。
    project_path: Option<PathBuf>,
    /// 是否已手动设置 project_path（区分"未设置"和"设为 None"）
    project_path_set: bool,
    /// CLI 参数覆盖
    overrides: ConfigOverrides,
}

impl ConfigLoader {
    /// 使用默认路径创建 ConfigLoader。
    /// global_path 默认 ~/.scode/config.yaml（通过 directories crate 获取）。
    /// project_path 默认为 None（load 时动态查找）。
    pub fn new() -> Self {
        let global_path =
            BaseDirs::new().map(|dirs| dirs.home_dir().join(".scode").join("config.yaml"));

        Self {
            global_path,
            project_path: None,
            project_path_set: false,
            overrides: ConfigOverrides::default(),
        }
    }

    /// 自定义全局配置路径。传入 None 表示跳过全局配置加载。
    pub fn with_global_path(mut self, path: Option<PathBuf>) -> Self {
        self.global_path = path;
        self
    }

    /// 自定义项目级配置路径。传入 None 表示跳过项目级配置加载。
    /// 传入 Some(path) 时直接使用该路径，不再向上查找。
    pub fn with_project_path(mut self, path: Option<PathBuf>) -> Self {
        self.project_path = path;
        self.project_path_set = true;
        self
    }

    /// 设置 CLI 参数覆盖。
    pub fn with_overrides(mut self, overrides: ConfigOverrides) -> Self {
        self.overrides = overrides;
        self
    }

    /// 执行完整的配置加载流程。
    ///
    /// 步骤：
    /// 1. 从 ScodeConfig::default() 序列化为 serde_yaml::Value 作为 base
    /// 2. 若 global_path 文件存在，读取 → 环境变量替换 → 解析为 Value → merge
    /// 3. 若 project_path 未手动设置，调用 find_project_config(cwd) 查找
    /// 4. 若 project_path 文件存在，读取 → 环境变量替换 → 解析为 Value → merge
    /// 5. 应用 SCODE_ 前缀环境变量覆盖
    /// 6. 应用 ConfigOverrides
    /// 7. 将最终 Value 反序列化为 ScodeConfig
    pub fn load(&self) -> Result<ScodeConfig> {
        // 1. 默认值作为 base
        let default_config = ScodeConfig::default();
        let mut merged =
            serde_yaml::to_value(&default_config).map_err(|e| ScodeError::ConfigError {
                message: format!("failed to serialize default config: {}", e),
                source: Some(Box::new(e)),
            })?;

        // 2. 全局配置
        if let Some(ref global_path) = self.global_path {
            if global_path.exists() {
                let content =
                    std::fs::read_to_string(global_path).map_err(|e| ScodeError::IoError {
                        message: format!("failed to read global config: {}", e),
                        path: Some(global_path.clone()),
                        source: Some(e),
                    })?;
                let expanded = expand_env_vars(&content)?;
                let mut global_val: Value =
                    serde_yaml::from_str(&expanded).map_err(|e| ScodeError::ParseError {
                        format: "yaml".to_string(),
                        message: format!(
                            "failed to parse global config {}: {}",
                            global_path.display(),
                            e
                        ),
                        source: Some(Box::new(e)),
                    })?;
                expand_env_vars_in_value(&mut global_val)?;
                merged = merge_yaml_values(&merged, &global_val);
            }
        }

        // 3. 项目级配置路径
        let project_path = if self.project_path_set {
            self.project_path.clone()
        } else {
            std::env::current_dir()
                .ok()
                .and_then(|cwd| find_project_config(&cwd))
        };

        // 4. 项目级配置
        if let Some(ref proj_path) = project_path {
            if proj_path.exists() {
                let content =
                    std::fs::read_to_string(proj_path).map_err(|e| ScodeError::IoError {
                        message: format!("failed to read project config: {}", e),
                        path: Some(proj_path.clone()),
                        source: Some(e),
                    })?;
                let expanded = expand_env_vars(&content)?;
                let mut proj_val: Value =
                    serde_yaml::from_str(&expanded).map_err(|e| ScodeError::ParseError {
                        format: "yaml".to_string(),
                        message: format!(
                            "failed to parse project config {}: {}",
                            proj_path.display(),
                            e
                        ),
                        source: Some(Box::new(e)),
                    })?;
                expand_env_vars_in_value(&mut proj_val)?;
                merged = merge_yaml_values(&merged, &proj_val);
            }
        }

        // 5. SCODE_ 前缀环境变量覆盖
        apply_env_overrides(&mut merged);

        // 6. CLI overrides
        apply_cli_overrides(&mut merged, &self.overrides);

        // 7. 反序列化为 ScodeConfig
        let config: ScodeConfig =
            serde_yaml::from_value(merged).map_err(|e| ScodeError::ConfigError {
                message: format!("failed to deserialize merged config: {}", e),
                source: Some(Box::new(e)),
            })?;

        Ok(config)
    }
}

impl Default for ConfigLoader {
    fn default() -> Self {
        Self::new()
    }
}

/// 从 `start_dir` 开始向上逐级查找 `.scode/config.yaml`。
///
/// 查找逻辑：
/// 1. 检查 `start_dir/.scode/config.yaml` 是否存在
/// 2. 不存在则检查 parent 目录
/// 3. 重复直到文件系统根目录
/// 4. 找到返回 Some(PathBuf)，未找到返回 None
pub fn find_project_config(start_dir: &Path) -> Option<PathBuf> {
    let mut current = start_dir.to_path_buf();
    loop {
        let candidate = current.join(".scode").join("config.yaml");
        if candidate.exists() {
            return Some(candidate);
        }
        if !current.pop() {
            return None;
        }
    }
}

/// 将 `SCODE_` 前缀的环境变量映射到配置树。
///
/// 映射规则：`SCODE_GENERAL_LOG_LEVEL=debug` → `general.log_level = "debug"`
/// - 前缀 `SCODE_` 后，按 `_` 拆分
/// - 已知的配置段（general、context、retry、plugins、keybindings、providers）作为顶级键
/// - 其余部分作为字段名（保留下划线）
/// - 值优先解析为数字，否则作为字符串
fn apply_env_overrides(merged: &mut Value) {
    let prefix = "SCODE_";
    let known_sections = &[
        "general",
        "context",
        "retry",
        "plugins",
        "keybindings",
        "providers",
    ];

    for (key, value) in std::env::vars() {
        if !key.starts_with(prefix) {
            continue;
        }
        let remainder = &key[prefix.len()..];
        if remainder.is_empty() {
            continue;
        }

        // 转为小写以便匹配
        let remainder_lower = remainder.to_lowercase();

        // 查找第一个已知的配置段
        let parts: Vec<&str> = remainder_lower.split('_').collect();

        // 找到第一个已知配置段的位置
        let section_pos = parts.iter().position(|p| known_sections.contains(p));

        let result_parts = if let Some(pos) = section_pos {
            // 从已知配置段开始，将后续部分合并为字段名
            let mut result = Vec::new();
            result.push(parts[pos].to_string());
            if pos + 1 < parts.len() {
                result.push(parts[pos + 1..].join("_"));
            }
            result
        } else {
            // 没有找到已知配置段，将所有部分合并为单个字段名
            vec![parts.join("_")]
        };

        // 尝试解析为数字，否则作为字符串
        let yaml_value = if let Ok(num) = value.parse::<i64>() {
            Value::Number(serde_yaml::Number::from(num))
        } else if let Ok(num) = value.parse::<u64>() {
            Value::Number(serde_yaml::Number::from(num))
        } else {
            Value::String(value)
        };

        set_nested_value(merged, &result_parts, yaml_value);
    }
}

/// 在 YAML Value 树中按 key 路径设置值。
/// 路径中不存在的中间 key 自动创建为 Mapping。
fn set_nested_value(root: &mut Value, keys: &[String], value: Value) {
    if keys.is_empty() {
        return;
    }

    let mut current = root;
    for (i, key) in keys.iter().enumerate() {
        let yaml_key = Value::String(key.clone());
        if i == keys.len() - 1 {
            // 最后一级，设置值
            if let Value::Mapping(map) = current {
                map.insert(yaml_key, value);
            }
            return;
        }
        // 中间级，确保是 Mapping
        if !current.is_mapping() {
            *current = Value::Mapping(serde_yaml::Mapping::new());
        }
        let map = current.as_mapping_mut().unwrap();
        if !map.contains_key(&yaml_key) {
            map.insert(yaml_key.clone(), Value::Mapping(serde_yaml::Mapping::new()));
        }
        current = map.get_mut(&yaml_key).unwrap();
    }
}

/// 将 ConfigOverrides 中非 None 的字段应用到配置树。
fn apply_cli_overrides(merged: &mut Value, overrides: &ConfigOverrides) {
    if let Some(ref log_level) = overrides.log_level {
        set_nested_value(
            merged,
            &["general".into(), "log_level".into()],
            Value::String(log_level.clone()),
        );
    }
    if let Some(ref default_model) = overrides.default_model {
        set_nested_value(
            merged,
            &["general".into(), "default_model".into()],
            Value::String(default_model.clone()),
        );
    }
    if let Some(ref language) = overrides.language {
        set_nested_value(
            merged,
            &["general".into(), "language".into()],
            Value::String(language.clone()),
        );
    }
    if let Some(ref theme) = overrides.theme {
        set_nested_value(
            merged,
            &["general".into(), "theme".into()],
            Value::String(theme.clone()),
        );
    }
    if let Some(max_tokens) = overrides.max_tokens {
        set_nested_value(
            merged,
            &["context".into(), "max_tokens".into()],
            Value::Number(serde_yaml::Number::from(max_tokens)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    use crate::model::{LogLevel, Theme};

    #[test]
    fn test_loader_new() {
        let loader = ConfigLoader::new();
        assert!(loader.global_path.is_some());
        // 默认 project_path 应该是 None
        assert!(!loader.project_path_set);
        assert!(loader.project_path.is_none());
    }

    #[test]
    fn test_loader_with_custom_paths() {
        let loader = ConfigLoader::new()
            .with_global_path(Some(PathBuf::from("/custom/global.yaml")))
            .with_project_path(Some(PathBuf::from("/custom/project.yaml")));
        assert_eq!(
            loader.global_path,
            Some(PathBuf::from("/custom/global.yaml"))
        );
        assert_eq!(
            loader.project_path,
            Some(PathBuf::from("/custom/project.yaml"))
        );
        assert!(loader.project_path_set);
    }

    #[test]
    fn test_loader_with_overrides() {
        let overrides = ConfigOverrides {
            log_level: Some("debug".to_string()),
            ..Default::default()
        };
        let loader = ConfigLoader::new().with_overrides(overrides);
        assert_eq!(loader.overrides.log_level, Some("debug".to_string()));
    }

    #[test]
    fn test_find_project_config_found() {
        let temp_dir = TempDir::new().unwrap();
        let scode_dir = temp_dir.path().join(".scode");
        fs::create_dir_all(&scode_dir).unwrap();
        let config_path = scode_dir.join("config.yaml");
        fs::write(&config_path, "test: value").unwrap();

        let result = find_project_config(temp_dir.path());
        assert_eq!(result, Some(config_path));
    }

    #[test]
    fn test_find_project_config_not_found() {
        let temp_dir = TempDir::new().unwrap();
        let result = find_project_config(temp_dir.path());
        assert!(result.is_none());
    }

    #[test]
    fn test_find_project_config_nested() {
        let temp_dir = TempDir::new().unwrap();
        let scode_dir = temp_dir.path().join(".scode");
        fs::create_dir_all(&scode_dir).unwrap();
        let config_path = scode_dir.join("config.yaml");
        fs::write(&config_path, "test: value").unwrap();

        // 在子目录中查找，应该向上找到 .scode/config.yaml
        let sub_dir = temp_dir.path().join("deeply/nested/subdir");
        fs::create_dir_all(&sub_dir).unwrap();

        let result = find_project_config(&sub_dir);
        assert_eq!(result, Some(config_path));
    }

    #[test]
    fn test_find_project_config_stops_at_root() {
        let result = find_project_config(Path::new("/"));
        // 根目录不应该有 .scode/config.yaml
        assert!(result.is_none());
    }

    #[test]
    fn test_load_default_only() {
        let loader = ConfigLoader::new()
            .with_global_path(None)
            .with_project_path(None);
        let config = loader.load().unwrap();
        // 默认配置应该有 anthropic provider
        assert!(config.providers.contains_key("anthropic"));
    }

    #[test]
    fn test_load_with_global_config() {
        let temp_dir = TempDir::new().unwrap();
        let global_config = temp_dir.path().join("config.yaml");
        fs::write(
            &global_config,
            r#"
general:
  log_level: debug
  language: zh-CN
"#,
        )
        .unwrap();

        let loader = ConfigLoader::new()
            .with_global_path(Some(global_config))
            .with_project_path(None);
        let config = loader.load().unwrap();
        assert_eq!(config.general.log_level, LogLevel::Debug);
        assert_eq!(config.general.language, "zh-CN");
    }

    #[test]
    fn test_load_with_project_config_override_global() {
        let temp_dir = TempDir::new().unwrap();
        let global_config = temp_dir.path().join("global.yaml");
        fs::write(
            &global_config,
            r#"
general:
  log_level: info
  language: en-US
"#,
        )
        .unwrap();

        let project_dir = temp_dir.path().join("project");
        fs::create_dir_all(&project_dir).unwrap();
        let scode_dir = project_dir.join(".scode");
        fs::create_dir_all(&scode_dir).unwrap();
        let project_config = scode_dir.join("config.yaml");
        fs::write(
            &project_config,
            r#"
general:
  log_level: debug
"#,
        )
        .unwrap();

        let loader = ConfigLoader::new()
            .with_global_path(Some(global_config))
            .with_project_path(Some(project_config));
        let config = loader.load().unwrap();
        // project 覆盖 global
        assert_eq!(config.general.log_level, LogLevel::Debug);
        // global 的 language 保留
        assert_eq!(config.general.language, "en-US");
    }

    #[test]
    fn test_load_with_cli_overrides() {
        let temp_dir = TempDir::new().unwrap();
        let global_config = temp_dir.path().join("config.yaml");
        fs::write(
            &global_config,
            r#"
general:
  log_level: info
  theme: dark
"#,
        )
        .unwrap();

        let overrides = ConfigOverrides {
            log_level: Some("debug".to_string()),
            theme: Some("light".to_string()),
            ..Default::default()
        };

        let loader = ConfigLoader::new()
            .with_global_path(Some(global_config))
            .with_project_path(None)
            .with_overrides(overrides);
        let config = loader.load().unwrap();
        assert_eq!(config.general.log_level, LogLevel::Debug);
        assert_eq!(config.general.theme, Theme::Light);
    }

    #[test]
    fn test_load_with_env_override() {
        std::env::set_var("SCODE_GENERAL_LOG_LEVEL", "debug");
        std::env::set_var("SCODE_CONTEXT_MAX_TOKENS", "12345");

        // 验证环境变量已设置
        assert_eq!(std::env::var("SCODE_GENERAL_LOG_LEVEL").unwrap(), "debug");
        assert_eq!(std::env::var("SCODE_CONTEXT_MAX_TOKENS").unwrap(), "12345");

        let loader = ConfigLoader::new()
            .with_global_path(None)
            .with_project_path(None);
        let config = loader.load().unwrap();
        assert_eq!(config.general.log_level, LogLevel::Debug);
        assert_eq!(config.context.max_tokens, 12345);

        std::env::remove_var("SCODE_GENERAL_LOG_LEVEL");
        std::env::remove_var("SCODE_CONTEXT_MAX_TOKENS");
    }

    #[test]
    fn test_set_nested_value() {
        let mut value = Value::Mapping(serde_yaml::Mapping::new());
        set_nested_value(
            &mut value,
            &["general".into(), "log_level".into()],
            Value::String("debug".to_string()),
        );
        assert_eq!(
            value["general"]["log_level"],
            Value::String("debug".to_string())
        );
    }

    #[test]
    fn test_set_nested_value_create_intermediate() {
        let mut value = Value::Mapping(serde_yaml::Mapping::new());
        set_nested_value(
            &mut value,
            &["level1".into(), "level2".into(), "level3".into()],
            Value::String("deep".to_string()),
        );
        assert_eq!(
            value["level1"]["level2"]["level3"],
            Value::String("deep".to_string())
        );
    }

    #[test]
    fn test_load_with_env_var_expansion() {
        std::env::set_var("TEST_API_KEY", "sk-test-key-12345");

        let temp_dir = TempDir::new().unwrap();
        let config_path = temp_dir.path().join("config.yaml");
        fs::write(
            &config_path,
            r#"
providers:
  test:
    api_key: "${TEST_API_KEY}"
"#,
        )
        .unwrap();

        let loader = ConfigLoader::new()
            .with_global_path(Some(config_path))
            .with_project_path(None);
        let config = loader.load().unwrap();
        assert_eq!(
            config.providers.get("test").unwrap().api_key,
            "sk-test-key-12345"
        );

        std::env::remove_var("TEST_API_KEY");
    }

    #[test]
    fn test_load_with_env_var_default() {
        std::env::remove_var("NONEXISTENT_VAR");

        let temp_dir = TempDir::new().unwrap();
        let config_path = temp_dir.path().join("config.yaml");
        fs::write(
            &config_path,
            r#"
providers:
  test:
    api_key: "${NONEXISTENT_VAR:-fallback-key}"
"#,
        )
        .unwrap();

        let loader = ConfigLoader::new()
            .with_global_path(Some(config_path))
            .with_project_path(None);
        let config = loader.load().unwrap();
        assert_eq!(
            config.providers.get("test").unwrap().api_key,
            "fallback-key"
        );
    }
}

//! scode 配置数据模型
//!
//! 定义全部配置 struct/enum 及 YAML 序列化/反序列化。
//! 不包含文件加载和环境变量替换逻辑（见 spec 04）。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use scode_core::{Result, ScodeError};

// ──────────────────────────────────────────
// 顶层配置
// ──────────────────────────────────────────

/// scode 完整配置，对应 config.yaml 根结构
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ScodeConfig {
    /// 通用设置
    pub general: GeneralConfig,
    /// LLM Provider 配置，key 为 provider 名称
    pub providers: HashMap<String, ProviderConfig>,
    /// 上下文管理配置
    pub context: ContextConfig,
    /// 重试策略配置
    pub retry: RetryConfig,
    /// 插件配置
    pub plugins: PluginConfig,
    /// 快捷键绑定
    pub keybindings: KeybindingsConfig,
}

impl ScodeConfig {
    /// 从 YAML 字符串反序列化为配置
    pub fn from_yaml_str(s: &str) -> Result<Self> {
        serde_yaml::from_str(s).map_err(|e| ScodeError::ConfigError {
            message: format!("failed to parse YAML config: {e}"),
            source: Some(Box::new(e)),
        })
    }

    /// 将配置序列化为 YAML 字符串
    pub fn to_yaml_str(&self) -> Result<String> {
        serde_yaml::to_string(self).map_err(|e| ScodeError::ConfigError {
            message: format!("failed to serialize config to YAML: {e}"),
            source: Some(Box::new(e)),
        })
    }
}

impl Default for ScodeConfig {
    fn default() -> Self {
        let mut providers = HashMap::new();
        providers.insert(
            "anthropic".to_string(),
            ProviderConfig {
                api_key: "${ANTHROPIC_API_KEY}".to_string(),
                base_url: Some("https://api.anthropic.com".to_string()),
                models: vec![
                    "claude-sonnet-4-6".to_string(),
                    "claude-haiku-4-5".to_string(),
                ],
                max_tokens: Some(8192),
            },
        );
        providers.insert(
            "openai".to_string(),
            ProviderConfig {
                api_key: "${OPENAI_API_KEY}".to_string(),
                base_url: Some("https://api.openai.com/v1".to_string()),
                models: vec![],
                max_tokens: None,
            },
        );
        Self {
            general: GeneralConfig::default(),
            providers,
            context: ContextConfig::default(),
            retry: RetryConfig::default(),
            plugins: PluginConfig::default(),
            keybindings: KeybindingsConfig::default(),
        }
    }
}

// ──────────────────────────────────────────
// general
// ──────────────────────────────────────────

/// 通用配置
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GeneralConfig {
    /// 默认使用的模型标识
    pub default_model: String,
    /// 主题
    pub theme: Theme,
    /// 界面语言 locale
    pub language: String,
    /// 日志级别
    pub log_level: LogLevel,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            default_model: "claude-sonnet-4-6".to_string(),
            theme: Theme::Dark,
            language: "zh-CN".to_string(),
            log_level: LogLevel::Info,
        }
    }
}

/// 主题
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Dark,
    Light,
    Auto,
}

impl Default for Theme {
    fn default() -> Self {
        Self::Dark
    }
}

/// 日志级别
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

impl Default for LogLevel {
    fn default() -> Self {
        Self::Info
    }
}

// ──────────────────────────────────────────
// providers
// ──────────────────────────────────────────

/// 单个 LLM Provider 的配置
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct ProviderConfig {
    /// API 密钥（可含 ${ENV_VAR} 占位符，替换在 spec 04 处理）
    pub api_key: String,
    /// API 基础 URL
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    /// 该 Provider 支持的模型列表
    pub models: Vec<String>,
    /// 单次响应最大 token 数
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
}

// ──────────────────────────────────────────
// context
// ──────────────────────────────────────────

/// 上下文管理配置
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ContextConfig {
    /// 上下文窗口最大 token 数
    pub max_tokens: u64,
    /// 上下文截断策略
    pub strategy: ContextStrategy,
    /// 保留的历史消息条数
    pub history_size: u32,
}

impl Default for ContextConfig {
    fn default() -> Self {
        Self {
            max_tokens: 200_000,
            strategy: ContextStrategy::SlidingWindow,
            history_size: 50,
        }
    }
}

/// 上下文截断策略
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ContextStrategy {
    SlidingWindow,
    Summary,
}

impl Default for ContextStrategy {
    fn default() -> Self {
        Self::SlidingWindow
    }
}

// ──────────────────────────────────────────
// retry
// ──────────────────────────────────────────

/// 重试策略配置
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RetryConfig {
    /// 最大重试次数
    pub max_attempts: u32,
    /// 初始延迟（毫秒）
    pub initial_delay_ms: u64,
    /// 最大延迟（毫秒）
    pub max_delay_ms: u64,
    /// 退避乘数
    pub backoff_multiplier: f64,
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_attempts: 10,
            initial_delay_ms: 1000,
            max_delay_ms: 60_000,
            backoff_multiplier: 2.0,
        }
    }
}

// ──────────────────────────────────────────
// plugins
// ──────────────────────────────────────────

/// 插件配置
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PluginConfig {
    /// 启用的插件列表
    pub enabled: Vec<String>,
    /// 禁用的插件列表
    pub disabled: Vec<String>,
    /// 插件目录路径
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin_dir: Option<String>,
}

impl Default for PluginConfig {
    fn default() -> Self {
        Self {
            enabled: vec![
                "provider-anthropic".to_string(),
                "renderer-markdown".to_string(),
            ],
            disabled: vec![],
            plugin_dir: Some("~/.scode/plugins".to_string()),
        }
    }
}

// ──────────────────────────────────────────
// keybindings
// ──────────────────────────────────────────

/// 快捷键绑定配置
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct KeybindingsConfig {
    /// 发送消息
    pub send: String,
    /// 取消当前操作
    pub cancel: String,
    /// 退出程序
    pub exit: String,
    /// 向上滚动
    pub scroll_up: String,
    /// 向下滚动
    pub scroll_down: String,
}

impl Default for KeybindingsConfig {
    fn default() -> Self {
        Self {
            send: "Enter".to_string(),
            cancel: "Ctrl+C".to_string(),
            exit: "Ctrl+D".to_string(),
            scroll_up: "PgUp".to_string(),
            scroll_down: "PgDn".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_deserialize_full_yaml() {
        let yaml = r#"
general:
  default_model: "claude-sonnet-4-6"
  theme: dark
  language: "en-US"
  log_level: debug
providers:
  anthropic:
    api_key: "sk-ant-test"
    base_url: "https://api.anthropic.com"
    models: ["claude-sonnet-4-6", "claude-haiku-4-5"]
    max_tokens: 8192
context:
  max_tokens: 200000
  strategy: sliding_window
  history_size: 50
retry:
  max_attempts: 5
  initial_delay_ms: 500
  max_delay_ms: 30000
  backoff_multiplier: 1.5
plugins:
  enabled: ["plugin1", "plugin2"]
  disabled: ["plugin3"]
  plugin_dir: "/custom/plugins"
keybindings:
  send: "Return"
  cancel: "Esc"
  exit: "Ctrl+Q"
  scroll_up: "Up"
  scroll_down: "Down"
"#;
        let config = ScodeConfig::from_yaml_str(yaml).unwrap();
        assert_eq!(config.general.default_model, "claude-sonnet-4-6");
        assert_eq!(config.general.theme, Theme::Dark);
        assert_eq!(config.general.language, "en-US");
        assert_eq!(config.general.log_level, LogLevel::Debug);
        assert_eq!(config.providers.len(), 1);
        assert_eq!(config.providers["anthropic"].api_key, "sk-ant-test");
        assert_eq!(
            config.providers["anthropic"].base_url,
            Some("https://api.anthropic.com".to_string())
        );
        assert_eq!(config.context.max_tokens, 200000);
        assert_eq!(config.context.strategy, ContextStrategy::SlidingWindow);
        assert_eq!(config.retry.max_attempts, 5);
        assert_eq!(config.retry.initial_delay_ms, 500);
        assert_eq!(config.plugins.enabled.len(), 2);
        assert_eq!(config.keybindings.send, "Return");
    }

    #[test]
    fn test_missing_optional_fields_use_defaults() {
        let yaml = r#"
general:
  default_model: "gpt-4"
"#;
        let config = ScodeConfig::from_yaml_str(yaml).unwrap();
        assert_eq!(config.general.default_model, "gpt-4");
        // 其余字段应等于默认值
        assert_eq!(config.general.theme, Theme::Dark);
        assert_eq!(config.general.language, "zh-CN");
        assert_eq!(config.general.log_level, LogLevel::Info);
        assert_eq!(config.context.max_tokens, 200000);
        assert_eq!(config.retry.max_attempts, 10);
    }

    #[test]
    fn test_empty_yaml_returns_default() {
        let config = ScodeConfig::from_yaml_str("{}").unwrap();
        let default = ScodeConfig::default();
        assert_eq!(config, default);
    }

    #[test]
    fn test_invalid_enum_value_errors() {
        let yaml = r#"
general:
  default_model: "test"
  theme: rainbow
"#;
        let result = ScodeConfig::from_yaml_str(yaml);
        assert!(result.is_err());
        let err = result.unwrap_err();
        let err_msg = format!("{err}");
        assert!(err_msg.contains("config error"));
    }

    #[test]
    fn test_invalid_context_strategy_errors() {
        let yaml = r#"
context:
  strategy: random
"#;
        let result = ScodeConfig::from_yaml_str(yaml);
        assert!(result.is_err());
    }

    #[test]
    fn test_serialize_deserialize_roundtrip() {
        let original = ScodeConfig::default();
        let yaml = original.to_yaml_str().unwrap();
        let deserialized = ScodeConfig::from_yaml_str(&yaml).unwrap();
        assert_eq!(original, deserialized);
    }

    #[test]
    fn test_default_values_are_reasonable() {
        let config = ScodeConfig::default();
        // 检查关键默认值
        assert_eq!(config.general.default_model, "claude-sonnet-4-6");
        assert_eq!(config.general.theme, Theme::Dark);
        assert_eq!(config.general.language, "zh-CN");
        assert_eq!(config.general.log_level, LogLevel::Info);
        assert_eq!(config.context.max_tokens, 200_000);
        assert_eq!(config.context.strategy, ContextStrategy::SlidingWindow);
        assert_eq!(config.context.history_size, 50);
        assert_eq!(config.retry.max_attempts, 10);
        assert_eq!(config.retry.initial_delay_ms, 1000);
        assert_eq!(config.retry.max_delay_ms, 60_000);
        assert_eq!(config.retry.backoff_multiplier, 2.0);
        // providers 应包含 anthropic 和 openai
        assert!(config.providers.contains_key("anthropic"));
        assert!(config.providers.contains_key("openai"));
        assert_eq!(
            config.providers["anthropic"].api_key,
            "${ANTHROPIC_API_KEY}"
        );
    }

    #[test]
    fn test_invalid_log_level_errors() {
        let yaml = r#"
general:
  default_model: "test"
  log_level: verbose
"#;
        let result = ScodeConfig::from_yaml_str(yaml);
        assert!(result.is_err());
    }
}

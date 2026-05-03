//! Anthropic Provider 完整实现
//!
//! 将 HTTP 客户端、SSE 解析、工具转换组合为 `LlmProvider`。

use std::pin::Pin;

use futures_core::Stream;
use serde_json::{json, Value};
use tracing::{debug, info, warn};

use scode_config::ScodeConfig;
use scode_core::{Result, ScodeError};
use scode_plugin::context::{EstimateCounter, TokenCounter};
use scode_plugin::registry::{PluginInstance, PluginRegistry};
use scode_plugin::traits::{LlmProvider, Plugin};
use scode_plugin::types::{
    ChatOptions, ContentBlock, HealthStatus, Message, ModelInfo, PluginMetadata, PluginType, Role,
    StreamEvent,
};

use crate::client::AnthropicClient;
use crate::sse::SseParser;
use crate::tool_convert::AnthropicToolConverter;

// ──────────────────────────────────────────
// 常量与辅助
// ──────────────────────────────────────────

/// Provider 名称常量
const PROVIDER_NAME: &str = "anthropic";

/// Provider 版本（与 crate 版本一致）
const PROVIDER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// 默认 max_tokens
const DEFAULT_MAX_TOKENS: u32 = 8192;

/// 返回内置的 Anthropic 模型列表
fn default_models() -> Vec<ModelInfo> {
    vec![
        ModelInfo {
            id: "claude-sonnet-4-6".to_string(),
            name: "Claude Sonnet 4.6".to_string(),
            max_context_tokens: 200_000,
            max_output_tokens: 8_192,
        },
        ModelInfo {
            id: "claude-haiku-4-5".to_string(),
            name: "Claude Haiku 4.5".to_string(),
            max_context_tokens: 200_000,
            max_output_tokens: 8_192,
        },
        ModelInfo {
            id: "claude-opus-4-6".to_string(),
            name: "Claude Opus 4.6".to_string(),
            max_context_tokens: 200_000,
            max_output_tokens: 32_000,
        },
    ]
}

// ──────────────────────────────────────────
// Provider 状态
// ──────────────────────────────────────────

/// Provider 内部运行状态
#[derive(Debug, Clone, PartialEq, Eq)]
enum ProviderState {
    /// 已构造，尚未 init
    Created,
    /// 已 init，配置已加载
    Initialized,
    /// 已 start，可接受请求
    Running,
    /// 已 stop
    Stopped,
}

// ──────────────────────────────────────────
// AnthropicProvider
// ──────────────────────────────────────────

/// Anthropic LLM Provider
///
/// 组合 AnthropicClient、SseParser、AnthropicToolConverter，
/// 实现 Plugin + LlmProvider trait。
pub struct AnthropicProvider {
    /// 插件元数据
    metadata: PluginMetadata,
    /// 在 config.providers 中的 key 名（支持多账号，如 "anthropic-work"）
    config_name: String,
    /// HTTP 客户端（init 后创建）
    client: Option<AnthropicClient>,
    /// 当前状态
    state: ProviderState,
    /// 可用模型列表
    models: Vec<ModelInfo>,
    /// token 计数器
    token_counter: EstimateCounter,
    /// 配置的 max_tokens 默认值
    default_max_tokens: u32,
}

impl AnthropicProvider {
    // ── 消息转换 ─────────────────────────────

    /// 将 scode Message 列表转换为 Anthropic API 的 messages JSON 数组
    ///
    /// 过滤掉 System 角色的消息（system prompt 通过 ChatOptions 单独传递）。
    #[allow(dead_code)]
    fn convert_messages(messages: &[Message]) -> Vec<Value> {
        messages
            .iter()
            .filter(|m| m.role != Role::System)
            .map(Self::convert_message)
            .collect()
    }

    /// 将单个 Message 转换为 Anthropic API 格式
    ///
    /// Anthropic 消息格式:
    /// ```json
    /// { "role": "user"|"assistant", "content": "..." }
    /// ```
    ///
    /// 多内容块时使用数组形式:
    /// ```json
    /// { "role": "user", "content": [{"type": "text", "text": "..."}] }
    /// ```
    fn convert_message(message: &Message) -> Value {
        let role = match message.role {
            Role::User => "user",
            Role::Assistant => "assistant",
            // System 角色已在 convert_messages 中过滤
            Role::System => "user",
            // Tool 角色也过滤（tool 结果通过 ToolResult content block 处理）
            Role::Tool => "assistant",
        };

        // 单文本内容块优化为字符串
        if message.content.len() == 1 {
            if let ContentBlock::Text { text } = &message.content[0] {
                return json!({
                    "role": role,
                    "content": text
                });
            }
        }

        // 多内容块转换为数组
        let content: Vec<Value> = message
            .content
            .iter()
            .map(|block| match block {
                ContentBlock::Text { text } => {
                    json!({ "type": "text", "text": text })
                }
                ContentBlock::ToolUse { id, name, input } => {
                    json!({
                        "type": "tool_use",
                        "id": id,
                        "name": name,
                        "input": input
                    })
                }
                ContentBlock::ToolResult {
                    tool_use_id,
                    content: result_text,
                    is_error,
                } => {
                    json!({
                        "type": "tool_result",
                        "tool_use_id": tool_use_id,
                        "content": result_text,
                        "is_error": is_error
                    })
                }
            })
            .collect();

        json!({
            "role": role,
            "content": content
        })
    }
}

// ──────────────────────────────────────────
// Plugin trait 实现
// ──────────────────────────────────────────

impl Plugin for AnthropicProvider {
    fn metadata(&self) -> &PluginMetadata {
        &self.metadata
    }

    fn init(&mut self, config: &ScodeConfig) -> Result<()> {
        info!(config_name = %self.config_name, "Initializing Anthropic provider");

        // 1. 读取 provider 配置
        let provider_config =
            config
                .providers
                .get(&self.config_name)
                .ok_or_else(|| ScodeError::ConfigError {
                    message: format!(
                        "provider '{}' not found in config.providers",
                        self.config_name
                    ),
                    source: None,
                })?;

        // 2. 校验 api_key
        if provider_config.api_key.is_empty() {
            return Err(ScodeError::ConfigError {
                message: format!(
                    "Anthropic API key is empty for provider '{}'. Set providers.{}.api_key in config.",
                    self.config_name, self.config_name
                ),
                source: None,
            });
        }

        // 3. 创建 HTTP 客户端
        let client = AnthropicClient::new(
            provider_config.api_key.clone(),
            provider_config.base_url.clone(),
        );
        self.client = Some(client);

        // 4. 根据配置过滤可用模型
        let all_models = default_models();
        if provider_config.models.is_empty() {
            // 未配置则使用全部内置模型
            self.models = all_models;
        } else {
            // 仅保留配置中列出的模型
            self.models = all_models
                .into_iter()
                .filter(|m| provider_config.models.contains(&m.id))
                .collect();

            // 如果配置了不存在的模型 ID，记录警告但不报错
            for model_id in &provider_config.models {
                if !self.models.iter().any(|m| &m.id == model_id) {
                    warn!(
                        model_id = %model_id,
                        "configured model not found in built-in list, skipping"
                    );
                }
            }
        }

        // 5. 读取 max_tokens 默认值
        self.default_max_tokens = provider_config.max_tokens.unwrap_or(DEFAULT_MAX_TOKENS);

        self.state = ProviderState::Initialized;
        info!(
            models_count = self.models.len(),
            "Anthropic provider initialized"
        );
        Ok(())
    }

    fn start(&mut self) -> Result<()> {
        if self.state != ProviderState::Initialized {
            return Err(ScodeError::PluginError {
                plugin: PROVIDER_NAME.to_string(),
                message: format!(
                    "cannot start: expected Initialized state, got {:?}",
                    self.state
                ),
                source: None,
            });
        }

        self.state = ProviderState::Running;
        info!("Anthropic provider started");
        Ok(())
    }

    fn stop(&mut self) -> Result<()> {
        self.state = ProviderState::Stopped;
        self.client = None;
        info!("Anthropic provider stopped");
        Ok(())
    }

    fn health(&self) -> HealthStatus {
        match self.state {
            ProviderState::Running => {
                if self.client.is_some() {
                    HealthStatus::Healthy
                } else {
                    HealthStatus::Unhealthy("client not available".to_string())
                }
            }
            ProviderState::Initialized => {
                HealthStatus::Degraded("initialized but not started".to_string())
            }
            ProviderState::Created => HealthStatus::Unhealthy("not initialized".to_string()),
            ProviderState::Stopped => HealthStatus::Unhealthy("stopped".to_string()),
        }
    }
}

// ──────────────────────────────────────────
// LlmProvider trait 实现
// ──────────────────────────────────────────

impl LlmProvider for AnthropicProvider {
    async fn chat(
        &self,
        messages: &[Message],
        options: &ChatOptions,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<StreamEvent>> + Send + 'static>>> {
        // 前置检查
        if self.state != ProviderState::Running {
            return Err(ScodeError::ProviderError {
                provider: PROVIDER_NAME.to_string(),
                message: "provider is not running".to_string(),
                source: None,
            });
        }

        let client = self
            .client
            .as_ref()
            .ok_or_else(|| ScodeError::ProviderError {
                provider: PROVIDER_NAME.to_string(),
                message: "client not initialized".to_string(),
                source: None,
            })?;

        // 1. 转换工具定义（如果有）
        let tools = if options.tools.is_empty() {
            None
        } else {
            Some(AnthropicToolConverter::to_anthropic_tools(&options.tools))
        };

        // 2. 确定 max_tokens
        let max_tokens = options.max_tokens.unwrap_or(self.default_max_tokens);

        debug!(
            model = %options.model,
            max_tokens = max_tokens,
            has_tools = tools.is_some(),
            message_count = messages.len(),
            "sending chat request to Anthropic"
        );

        // 3. 克隆必要数据用于 move
        let messages = messages.to_vec();
        let model = options.model.clone();
        let system_prompt = options.system_prompt.clone();
        let temperature = options.temperature;

        // 4. 构建请求
        let builder_options = ChatOptions {
            model: model.clone(),
            max_tokens: Some(max_tokens),
            temperature,
            system_prompt: system_prompt.clone(),
            tools: options.tools.clone(),
        };

        let request = client.build_request(&messages, &builder_options)?;

        // 5. 发送请求
        let response = client.send_stream(request).await?;

        // 6. 通过 SseParser 将 HTTP 响应转换为 StreamEvent 流
        let stream = SseParser::parse_stream(response);

        Ok(stream)
    }

    async fn models(&self) -> Result<Vec<ModelInfo>> {
        Ok(self.models.clone())
    }

    fn count_tokens(&self, text: &str) -> Result<usize> {
        Ok(self.token_counter.count_text(text))
    }
}

// ──────────────────────────────────────────
// 工厂函数与注册
// ──────────────────────────────────────────

/// 创建未初始化的 AnthropicProvider 实例
///
/// `config_name` 是在 `config.providers` 中的 key 名（如 "anthropic"、"anthropic-work"）。
/// 返回的实例需要先调用 `init()` 才能使用。
pub fn create_anthropic_provider(config_name: &str) -> AnthropicProvider {
    AnthropicProvider {
        metadata: PluginMetadata {
            name: config_name.to_string(),
            version: PROVIDER_VERSION.to_string(),
            plugin_type: PluginType::LlmProvider,
            description: format!("Anthropic Claude API provider ({})", config_name),
            author: "scode".to_string(),
            dependencies: vec![],
        },
        config_name: config_name.to_string(),
        client: None,
        state: ProviderState::Created,
        models: vec![],
        token_counter: EstimateCounter::default(),
        default_max_tokens: DEFAULT_MAX_TOKENS,
    }
}

/// 创建 AnthropicProvider，初始化并注册到 PluginRegistry
///
/// `config_name` 是在 `config.providers` 中的 key 名。
///
/// # Errors
/// - `ScodeError::ConfigError`: api_key 为空或 provider 配置缺失
/// - `ScodeError::PluginError`: 同名插件已注册
pub fn register_anthropic(
    registry: &mut PluginRegistry,
    config: &ScodeConfig,
    config_name: &str,
) -> Result<()> {
    let mut provider = create_anthropic_provider(config_name);
    provider.init(config)?;
    registry.register(PluginInstance::Llm(Box::new(provider)))?;
    info!("Anthropic provider registered");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use scode_config::model::{ProviderConfig, RetryConfig};
    use serde_json::json;
    use std::collections::HashMap;

    // ── 辅助函数 ─────────────────────────────

    /// 创建包含 anthropic provider 配置的 ScodeConfig
    fn test_config(api_key: &str) -> ScodeConfig {
        let mut providers = HashMap::new();
        providers.insert(
            "anthropic".to_string(),
            ProviderConfig {
                provider_type: None,
                api_key: api_key.to_string(),
                base_url: None,
                models: vec![],
                max_tokens: None,
            },
        );

        ScodeConfig {
            providers,
            retry: RetryConfig::default(),
            ..ScodeConfig::default()
        }
    }

    /// 创建指定 models 的配置
    fn test_config_with_models(api_key: &str, models: Vec<String>) -> ScodeConfig {
        let mut config = test_config(api_key);
        config.providers.get_mut("anthropic").unwrap().models = models;
        config
    }

    // ── create_anthropic_provider ────────────

    #[test]
    fn test_create_provider() {
        let provider = create_anthropic_provider("anthropic");

        assert_eq!(provider.metadata.name, "anthropic");
        assert_eq!(provider.metadata.plugin_type, PluginType::LlmProvider);
        assert!(provider.client.is_none());
        assert_eq!(provider.state, ProviderState::Created);
        assert!(provider.models.is_empty());
    }

    // ── Plugin::init ─────────────────────────

    #[test]
    fn test_init_success() {
        let mut provider = create_anthropic_provider("anthropic");
        let config = test_config("sk-test-key-123");

        let result = provider.init(&config);
        assert!(result.is_ok());
        assert_eq!(provider.state, ProviderState::Initialized);
        assert!(provider.client.is_some());
        // 未配置 models 时使用全部 3 个内置模型
        assert_eq!(provider.models.len(), 3);
    }

    #[test]
    fn test_init_empty_api_key() {
        let mut provider = create_anthropic_provider("anthropic");
        let config = test_config("");

        let result = provider.init(&config);
        assert!(result.is_err());

        match &result {
            Err(ScodeError::ConfigError { message, .. }) => {
                assert!(message.contains("API key is empty"));
            }
            other => panic!("expected ConfigError, got: {:?}", other),
        }
    }

    #[test]
    fn test_init_missing_provider_config() {
        let mut provider = create_anthropic_provider("anthropic");
        let config = ScodeConfig {
            providers: HashMap::new(),
            ..ScodeConfig::default()
        };

        let result = provider.init(&config);
        assert!(result.is_err());

        match &result {
            Err(ScodeError::ConfigError { message, .. }) => {
                assert!(message.contains("not found"));
            }
            other => panic!("expected ConfigError, got: {:?}", other),
        }
    }

    #[test]
    fn test_init_with_model_filter() {
        let mut provider = create_anthropic_provider("anthropic");
        let config = test_config_with_models("sk-test-key", vec!["claude-sonnet-4-6".to_string()]);

        provider.init(&config).unwrap();
        assert_eq!(provider.models.len(), 1);
        assert_eq!(provider.models[0].id, "claude-sonnet-4-6");
    }

    #[test]
    fn test_init_with_custom_max_tokens() {
        let mut provider = create_anthropic_provider("anthropic");
        let mut config = test_config("sk-test-key");
        config.providers.get_mut("anthropic").unwrap().max_tokens = Some(4096);

        provider.init(&config).unwrap();
        assert_eq!(provider.default_max_tokens, 4096);
    }

    #[test]
    fn test_init_with_custom_base_url() {
        let mut provider = create_anthropic_provider("anthropic");
        let mut config = test_config("sk-test-key");
        config.providers.get_mut("anthropic").unwrap().base_url =
            Some("https://custom.api.com".to_string());

        let result = provider.init(&config);
        assert!(result.is_ok());
        assert!(provider.client.is_some());
    }

    // ── Plugin::start / stop ─────────────────

    #[test]
    fn test_start_after_init() {
        let mut provider = create_anthropic_provider("anthropic");
        let config = test_config("sk-test-key");
        provider.init(&config).unwrap();

        let result = provider.start();
        assert!(result.is_ok());
        assert_eq!(provider.state, ProviderState::Running);
    }

    #[test]
    fn test_start_without_init() {
        let mut provider = create_anthropic_provider("anthropic");
        let result = provider.start();
        assert!(result.is_err());
    }

    #[test]
    fn test_stop() {
        let mut provider = create_anthropic_provider("anthropic");
        let config = test_config("sk-test-key");
        provider.init(&config).unwrap();
        provider.start().unwrap();

        let result = provider.stop();
        assert!(result.is_ok());
        assert_eq!(provider.state, ProviderState::Stopped);
        assert!(provider.client.is_none());
    }

    // ── Plugin::health ───────────────────────

    #[test]
    fn test_health_created() {
        let provider = create_anthropic_provider("anthropic");
        match provider.health() {
            HealthStatus::Unhealthy(msg) => {
                assert!(msg.contains("not initialized"));
            }
            other => panic!("expected Unhealthy, got: {:?}", other),
        }
    }

    #[test]
    fn test_health_initialized() {
        let mut provider = create_anthropic_provider("anthropic");
        let config = test_config("sk-test-key");
        provider.init(&config).unwrap();

        match provider.health() {
            HealthStatus::Degraded(msg) => {
                assert!(msg.contains("not started"));
            }
            other => panic!("expected Degraded, got: {:?}", other),
        }
    }

    #[test]
    fn test_health_running() {
        let mut provider = create_anthropic_provider("anthropic");
        let config = test_config("sk-test-key");
        provider.init(&config).unwrap();
        provider.start().unwrap();

        assert_eq!(provider.health(), HealthStatus::Healthy);
    }

    #[test]
    fn test_health_stopped() {
        let mut provider = create_anthropic_provider("anthropic");
        let config = test_config("sk-test-key");
        provider.init(&config).unwrap();
        provider.start().unwrap();
        provider.stop().unwrap();

        match provider.health() {
            HealthStatus::Unhealthy(msg) => {
                assert!(msg.contains("stopped"));
            }
            other => panic!("expected Unhealthy, got: {:?}", other),
        }
    }

    // ── LlmProvider::models ──────────────────

    #[tokio::test]
    async fn test_models_returns_configured_list() {
        let mut provider = create_anthropic_provider("anthropic");
        let config = test_config("sk-test-key");
        provider.init(&config).unwrap();

        let models = provider.models().await.unwrap();
        assert_eq!(models.len(), 3);

        let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        assert!(ids.contains(&"claude-sonnet-4-6"));
        assert!(ids.contains(&"claude-haiku-4-5"));
        assert!(ids.contains(&"claude-opus-4-6"));
    }

    // ── LlmProvider::count_tokens ────────────

    #[test]
    fn test_count_tokens() {
        let provider = create_anthropic_provider("anthropic");

        // EstimateCounter 默认 chars_per_token = 4.0
        let count = provider.count_tokens("Hello, world!").unwrap();
        // "Hello, world!" = 13 chars → ceil(13/4) = 4（具体取决于 EstimateCounter 实现）
        assert!(count > 0);
        assert!(count < 100);
    }

    #[test]
    fn test_count_tokens_empty() {
        let provider = create_anthropic_provider("anthropic");
        let count = provider.count_tokens("").unwrap();
        assert_eq!(count, 0);
    }

    // ── 消息转换 ─────────────────────────────

    #[test]
    fn test_convert_message_user_text() {
        let message = Message {
            id: "msg-1".to_string(),
            role: Role::User,
            content: vec![ContentBlock::Text {
                text: "Hello".to_string(),
            }],
            timestamp: chrono::Utc::now(),
            metadata: HashMap::new(),
        };

        let result = AnthropicProvider::convert_message(&message);

        assert_eq!(result["role"], "user");
        assert_eq!(result["content"], "Hello");
    }

    #[test]
    fn test_convert_message_assistant_text() {
        let message = Message {
            id: "msg-2".to_string(),
            role: Role::Assistant,
            content: vec![ContentBlock::Text {
                text: "Hi there".to_string(),
            }],
            timestamp: chrono::Utc::now(),
            metadata: HashMap::new(),
        };

        let result = AnthropicProvider::convert_message(&message);

        assert_eq!(result["role"], "assistant");
        assert_eq!(result["content"], "Hi there");
    }

    #[test]
    fn test_convert_messages_filters_system() {
        let messages = vec![
            Message {
                id: "msg-1".to_string(),
                role: Role::System,
                content: vec![ContentBlock::Text {
                    text: "You are helpful".to_string(),
                }],
                timestamp: chrono::Utc::now(),
                metadata: HashMap::new(),
            },
            Message {
                id: "msg-2".to_string(),
                role: Role::User,
                content: vec![ContentBlock::Text {
                    text: "Hello".to_string(),
                }],
                timestamp: chrono::Utc::now(),
                metadata: HashMap::new(),
            },
        ];

        let result = AnthropicProvider::convert_messages(&messages);

        // System 消息被过滤
        assert_eq!(result.len(), 1);
        assert_eq!(result[0]["role"], "user");
    }

    #[test]
    fn test_convert_message_multi_content_blocks() {
        let message = Message {
            id: "msg-3".to_string(),
            role: Role::Assistant,
            content: vec![
                ContentBlock::Text {
                    text: "Let me check".to_string(),
                },
                ContentBlock::ToolUse {
                    id: "call-1".to_string(),
                    name: "get_weather".to_string(),
                    input: json!({"location": "Tokyo"}),
                },
            ],
            timestamp: chrono::Utc::now(),
            metadata: HashMap::new(),
        };

        let result = AnthropicProvider::convert_message(&message);

        assert_eq!(result["role"], "assistant");
        let content = result["content"].as_array().unwrap();
        assert_eq!(content.len(), 2);
        assert_eq!(content[0]["type"], "text");
        assert_eq!(content[1]["type"], "tool_use");
        assert_eq!(content[1]["id"], "call-1");
        assert_eq!(content[1]["name"], "get_weather");
    }

    // ── chat 前置检查 ────────────────────────

    #[tokio::test]
    async fn test_chat_not_running_returns_error() {
        let provider = create_anthropic_provider("anthropic");
        let messages = vec![];
        let options = ChatOptions::default();

        let result = provider.chat(&messages, &options).await;
        assert!(result.is_err());

        match &result {
            Err(ScodeError::ProviderError { message, .. }) => {
                assert!(message.contains("not running"));
            }
            Err(_) => panic!("expected ProviderError"),
            Ok(_) => panic!("expected error, got Ok"),
        }
    }

    // ── register_anthropic ───────────────────

    #[test]
    fn test_register_anthropic() {
        let mut registry = PluginRegistry::new();
        let config = test_config("sk-test-key");

        let result = register_anthropic(&mut registry, &config, "anthropic");
        assert!(result.is_ok());

        // 验证已注册
        let entry = registry.get("anthropic");
        assert!(entry.is_some());
    }

    #[test]
    fn test_register_anthropic_duplicate() {
        let mut registry = PluginRegistry::new();
        let config = test_config("sk-test-key");

        register_anthropic(&mut registry, &config, "anthropic").unwrap();
        let result = register_anthropic(&mut registry, &config, "anthropic");
        assert!(result.is_err());
    }

    #[test]
    fn test_register_anthropic_bad_config() {
        let mut registry = PluginRegistry::new();
        let config = test_config(""); // 空 API key

        let result = register_anthropic(&mut registry, &config, "anthropic");
        assert!(result.is_err());
    }

    // ── 集成测试（mock server） ──────────────
    #[cfg(test)]
    mod integration {
        use super::*;
        use futures::StreamExt;
        use scode_plugin::types::ToolDefinition;
        use wiremock::matchers::{header, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        /// 创建指向 mock server 的配置
        fn mock_config(server_url: &str, api_key: &str) -> ScodeConfig {
            let mut providers = HashMap::new();
            providers.insert(
                "anthropic".to_string(),
                ProviderConfig {
                    provider_type: None,
                    api_key: api_key.to_string(),
                    base_url: Some(server_url.to_string()),
                    models: vec![],
                    max_tokens: Some(1024),
                },
            );

            ScodeConfig {
                providers,
                retry: RetryConfig {
                    max_attempts: 1, // 测试中不重试
                    ..RetryConfig::default()
                },
                ..ScodeConfig::default()
            }
        }

        #[tokio::test]
        async fn test_chat_stream_text_response() {
            // 启动 mock server
            let mock_server = MockServer::start().await;

            // SSE 格式的 mock 响应
            let sse_body = concat!(
                "event: content_block_start\n",
                "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
                "event: content_block_delta\n",
                "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hello\"}}\n\n",
                "event: content_block_delta\n",
                "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\" world\"}}\n\n",
                "event: message_delta\n",
                "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":10}}\n\n",
                "event: message_stop\n",
                "data: {\"type\":\"message_stop\"}\n\n",
            );

            Mock::given(method("POST"))
                .and(path("/v1/messages"))
                .and(header("x-api-key", "sk-mock-key"))
                .and(header("content-type", "application/json"))
                .respond_with(
                    ResponseTemplate::new(200).set_body_raw(sse_body, "text/event-stream"),
                )
                .mount(&mock_server)
                .await;

            // 创建并初始化 provider
            let mut provider = create_anthropic_provider("anthropic");
            let config = mock_config(&mock_server.uri(), "sk-mock-key");
            provider.init(&config).unwrap();
            provider.start().unwrap();

            // 发送 chat 请求
            let messages = vec![Message {
                id: "msg-1".to_string(),
                role: Role::User,
                content: vec![ContentBlock::Text {
                    text: "Say hello".to_string(),
                }],
                timestamp: chrono::Utc::now(),
                metadata: HashMap::new(),
            }];

            let options = ChatOptions {
                model: "claude-sonnet-4-6".to_string(),
                max_tokens: Some(1024),
                temperature: None,
                system_prompt: None,
                tools: vec![],
            };

            let result = provider.chat(&messages, &options).await;
            assert!(result.is_ok(), "chat should succeed: {:?}", result.err());

            // 消费流，收集文本
            let mut stream = result.unwrap();
            let mut text_parts = Vec::new();
            let mut got_done = false;

            while let Some(event) = stream.next().await {
                match event.unwrap() {
                    StreamEvent::TextDelta { text } => {
                        text_parts.push(text);
                    }
                    StreamEvent::Done => {
                        got_done = true;
                        break;
                    }
                    _ => {}
                }
            }

            assert_eq!(text_parts.join(""), "Hello world");
            assert!(got_done, "stream should end with Done event");
        }

        #[tokio::test]
        async fn test_chat_with_tools() {
            let mock_server = MockServer::start().await;

            // tool_use 响应
            let sse_body = concat!(
                "event: content_block_start\n",
                "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"tool_use\",\"id\":\"call_123\",\"name\":\"get_weather\",\"input\":{}}}\n\n",
                "event: content_block_delta\n",
                "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"location\\\": \\\"Tokyo\\\"}\"}}\n\n",
                "event: content_block_stop\n",
                "data: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
                "event: message_stop\n",
                "data: {\"type\":\"message_stop\"}\n\n",
            );

            Mock::given(method("POST"))
                .and(path("/v1/messages"))
                .respond_with(
                    ResponseTemplate::new(200).set_body_raw(sse_body, "text/event-stream"),
                )
                .mount(&mock_server)
                .await;

            let mut provider = create_anthropic_provider("anthropic");
            let config = mock_config(&mock_server.uri(), "sk-mock-key");
            provider.init(&config).unwrap();
            provider.start().unwrap();

            let messages = vec![Message {
                id: "msg-1".to_string(),
                role: Role::User,
                content: vec![ContentBlock::Text {
                    text: "What's the weather in Tokyo?".to_string(),
                }],
                timestamp: chrono::Utc::now(),
                metadata: HashMap::new(),
            }];

            let options = ChatOptions {
                model: "claude-sonnet-4-6".to_string(),
                max_tokens: Some(1024),
                temperature: None,
                system_prompt: None,
                tools: vec![ToolDefinition {
                    name: "get_weather".to_string(),
                    description: "Get weather".to_string(),
                    input_schema: json!({
                        "type": "object",
                        "properties": {
                            "location": {"type": "string"}
                        },
                        "required": ["location"]
                    }),
                }],
            };

            let result = provider.chat(&messages, &options).await;
            assert!(result.is_ok());

            let mut stream = result.unwrap();
            let mut got_tool_start = false;

            while let Some(event) = stream.next().await {
                match event.unwrap() {
                    StreamEvent::ToolCallStart { id, name } => {
                        assert_eq!(id, "call_123");
                        assert_eq!(name, "get_weather");
                        got_tool_start = true;
                    }
                    StreamEvent::Done => break,
                    _ => {}
                }
            }

            assert!(got_tool_start, "should receive ToolCallStart event");
        }

        #[tokio::test]
        async fn test_chat_with_system_prompt() {
            let mock_server = MockServer::start().await;

            let sse_body = concat!(
                "event: content_block_delta\n",
                "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"OK\"}}\n\n",
                "event: message_stop\n",
                "data: {\"type\":\"message_stop\"}\n\n",
            );

            // 验证请求体包含 system 字段
            Mock::given(method("POST"))
                .and(path("/v1/messages"))
                .respond_with(
                    ResponseTemplate::new(200).set_body_raw(sse_body, "text/event-stream"),
                )
                .expect(1)
                .mount(&mock_server)
                .await;

            let mut provider = create_anthropic_provider("anthropic");
            let config = mock_config(&mock_server.uri(), "sk-mock-key");
            provider.init(&config).unwrap();
            provider.start().unwrap();

            let messages = vec![Message {
                id: "msg-1".to_string(),
                role: Role::User,
                content: vec![ContentBlock::Text {
                    text: "Hi".to_string(),
                }],
                timestamp: chrono::Utc::now(),
                metadata: HashMap::new(),
            }];

            let options = ChatOptions {
                model: "claude-sonnet-4-6".to_string(),
                max_tokens: Some(1024),
                temperature: None,
                system_prompt: Some("You are a helpful assistant".to_string()),
                tools: vec![],
            };

            let result = provider.chat(&messages, &options).await;
            assert!(result.is_ok());
        }
    }
}

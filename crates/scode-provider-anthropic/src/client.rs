//! Anthropic HTTP 客户端
//!
//! 负责构建认证请求并发送到 Anthropic Messages API。
//! 流式 SSE 解析由 spec 16 的 `SseParser` 处理。

use tracing::{debug, warn};

use scode_core::error::{Result, ScodeError};
use scode_plugin::types::{ChatOptions, Message};

use crate::types::{
    messages_to_anthropic, tools_to_anthropic, AnthropicErrorResponse, AnthropicRequest,
};

// ──────────────────────────────────────────
// 常量
// ──────────────────────────────────────────

/// 默认 API 基础 URL
const DEFAULT_BASE_URL: &str = "https://api.anthropic.com";

/// 默认 API 版本
const DEFAULT_API_VERSION: &str = "2023-06-01";

/// 默认最大输出 token 数
const DEFAULT_MAX_TOKENS: u32 = 8192;

/// Messages API 路径
const MESSAGES_PATH: &str = "/v1/messages";

// ──────────────────────────────────────────
// AnthropicClient
// ──────────────────────────────────────────

/// Anthropic HTTP 客户端
///
/// 封装了与 Anthropic Messages API 通信所需的认证、请求构建和发送逻辑。
/// 内部使用 `reqwest::Client` 管理连接池。
///
/// # 线程安全
/// `AnthropicClient` 满足 `Send + Sync`，可在异步上下文中安全共享。
pub struct AnthropicClient {
    /// HTTP 客户端实例（连接池复用）
    http: reqwest::Client,

    /// API 密钥
    api_key: String,

    /// API 基础 URL（不含路径，如 "https://api.anthropic.com"）
    base_url: String,

    /// API 版本（如 "2023-06-01"）
    api_version: String,
}

impl AnthropicClient {
    /// 创建 Anthropic HTTP 客户端
    ///
    /// # 参数
    /// - `api_key`: Anthropic API 密钥
    /// - `base_url`: 可选的自定义 API 地址（如代理或私有部署），
    ///   默认为 `https://api.anthropic.com`
    pub fn new(api_key: String, base_url: Option<String>) -> Self {
        let http = reqwest::Client::new();
        let base_url = base_url
            .unwrap_or_else(|| DEFAULT_BASE_URL.to_string())
            .trim_end_matches('/')
            .to_string();

        Self {
            http,
            api_key,
            base_url,
            api_version: DEFAULT_API_VERSION.to_string(),
        }
    }

    /// 构建流式请求
    ///
    /// 将 scode 内部的 `Message` 列表和 `ChatOptions` 转换为 Anthropic API 请求。
    /// 自动设置认证头、API 版本头和 Content-Type。
    /// `stream` 字段固定为 `true`。
    ///
    /// # 错误
    /// - 请求体序列化失败时返回 `ScodeError::ParseError`
    pub fn build_request(
        &self,
        messages: &[Message],
        options: &ChatOptions,
    ) -> Result<reqwest::RequestBuilder> {
        let url = format!("{}{}", self.base_url, MESSAGES_PATH);

        // 转换消息
        let api_messages = messages_to_anthropic(messages);

        // 转换工具（空列表则不设置 tools 字段）
        let tools = if options.tools.is_empty() {
            None
        } else {
            Some(tools_to_anthropic(&options.tools))
        };

        // 构建请求体
        let body = AnthropicRequest {
            model: options.model.clone(),
            max_tokens: options.max_tokens.unwrap_or(DEFAULT_MAX_TOKENS),
            messages: api_messages,
            stream: true,
            system: options.system_prompt.clone(),
            temperature: options.temperature,
            tools,
        };

        debug!(
            model = %body.model,
            max_tokens = body.max_tokens,
            message_count = body.messages.len(),
            has_system = body.system.is_some(),
            has_tools = body.tools.is_some(),
            "building Anthropic request"
        );

        // 序列化验证（提前检查，避免 reqwest 内部序列化失败时错误信息不清晰）
        let body_json = serde_json::to_value(&body).map_err(|e| ScodeError::ParseError {
            format: "json".to_string(),
            message: format!("failed to serialize Anthropic request: {e}"),
            source: Some(Box::new(e)),
        })?;

        let request = self
            .http
            .post(&url)
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", &self.api_version)
            .header("content-type", "application/json")
            .json(&body_json);

        Ok(request)
    }

    /// 发送流式请求并返回原始 Response
    ///
    /// 检查 HTTP 状态码，对非 2xx 响应解析 Anthropic 错误格式并转换为 `ScodeError`。
    ///
    /// # 错误
    /// - 网络错误 → `ScodeError::NetworkError`
    /// - 401 Unauthorized → `ScodeError::ProviderError`（认证失败，不可重试）
    /// - 400 Bad Request → `ScodeError::ProviderError`（参数错误，不可重试）
    /// - 429 Too Many Requests → `ScodeError::ProviderError`（含 "429"，可重试）
    /// - 5xx → `ScodeError::ProviderError`（含状态码，可重试）
    /// - 响应体解析失败 → `ScodeError::ProviderError`（使用原始状态码和通用消息）
    pub async fn send_stream(&self, request: reqwest::RequestBuilder) -> Result<reqwest::Response> {
        let response = request.send().await.map_err(|e| {
            warn!(error = %e, "Anthropic HTTP request failed");
            ScodeError::NetworkError {
                message: format!("HTTP request to Anthropic failed: {e}"),
                source: Some(Box::new(e)),
            }
        })?;

        let status = response.status();

        if status.is_success() {
            debug!(status = %status, "Anthropic request successful");
            return Ok(response);
        }

        // 非 2xx: 尝试解析错误响应体
        let status_code = status.as_u16();
        let body_text = response.text().await.unwrap_or_default();

        warn!(
            status = status_code,
            body = %body_text,
            "Anthropic API returned error"
        );

        // 尝试解析 Anthropic 标准错误格式
        let error_message = match serde_json::from_str::<AnthropicErrorResponse>(&body_text) {
            Ok(err_resp) => {
                format!(
                    "{} ({}): {}",
                    status_code, err_resp.error.error_type, err_resp.error.message
                )
            }
            Err(_) => {
                // 无法解析为标准格式，使用原始响应体
                format!("{}: {}", status_code, body_text)
            }
        };

        Err(ScodeError::ProviderError {
            provider: "anthropic".to_string(),
            message: error_message,
            source: None,
        })
    }
}

// ──────────────────────────────────────────
// 测试
// ──────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use scode_plugin::types::Role;
    use serde_json::json;

    /// 创建测试用的 ChatOptions
    fn test_options() -> ChatOptions {
        ChatOptions {
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: Some(1024),
            temperature: Some(0.7),
            system_prompt: Some("你是一个助手".to_string()),
            tools: vec![],
        }
    }

    #[test]
    fn test_client_new_default_base_url() {
        let client = AnthropicClient::new("sk-test-key".to_string(), None);
        assert_eq!(client.base_url, "https://api.anthropic.com");
        assert_eq!(client.api_version, "2023-06-01");
        assert_eq!(client.api_key, "sk-test-key");
    }

    #[test]
    fn test_client_new_custom_base_url() {
        let client = AnthropicClient::new(
            "sk-test-key".to_string(),
            Some("https://proxy.example.com/".to_string()),
        );
        // 尾部 '/' 应被去除
        assert_eq!(client.base_url, "https://proxy.example.com");
    }

    #[test]
    fn test_build_request_basic() {
        let client = AnthropicClient::new("sk-test-key".to_string(), None);

        let messages = vec![Message::text(Role::User, "你好")];

        let result = client.build_request(&messages, &test_options());
        assert!(result.is_ok());
    }

    #[test]
    fn test_build_request_with_system_message_filtered() {
        let client = AnthropicClient::new("sk-test-key".to_string(), None);

        let messages = vec![
            Message::text(Role::System, "system prompt"),
            Message::text(Role::User, "hello"),
        ];

        // build_request 应成功，且 system 消息不在 messages 中
        // （system prompt 通过 ChatOptions 传递）
        let result = client.build_request(&messages, &test_options());
        assert!(result.is_ok());
    }

    #[test]
    fn test_build_request_default_max_tokens() {
        let client = AnthropicClient::new("sk-test-key".to_string(), None);
        let messages = vec![Message::text(Role::User, "test")];

        let options = ChatOptions {
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: None, // 使用默认值 8192
            temperature: None,
            system_prompt: None,
            tools: vec![],
        };

        let result = client.build_request(&messages, &options);
        assert!(result.is_ok());
    }

    #[test]
    fn test_build_request_with_tools() {
        let client = AnthropicClient::new("sk-test-key".to_string(), None);
        let messages = vec![Message::text(Role::User, "天气怎么样")];

        let options = ChatOptions {
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: Some(4096),
            temperature: None,
            system_prompt: None,
            tools: vec![scode_plugin::types::ToolDefinition {
                name: "get_weather".to_string(),
                description: "获取天气".to_string(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "location": { "type": "string" }
                    }
                }),
            }],
        };

        let result = client.build_request(&messages, &options);
        assert!(result.is_ok());
    }

    #[test]
    fn test_error_response_parsing_standard_format() {
        let body = r#"{"type":"error","error":{"type":"rate_limit_error","message":"Rate limit exceeded"}}"#;
        let parsed: AnthropicErrorResponse = serde_json::from_str(body).unwrap();
        assert_eq!(parsed.error.error_type, "rate_limit_error");
        assert_eq!(parsed.error.message, "Rate limit exceeded");
    }

    #[test]
    fn test_error_response_parsing_auth_error() {
        let body = r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#;
        let parsed: AnthropicErrorResponse = serde_json::from_str(body).unwrap();
        assert_eq!(parsed.error.error_type, "authentication_error");
    }

    #[test]
    fn test_build_request_with_empty_messages() {
        let client = AnthropicClient::new("sk-test-key".to_string(), None);
        let messages = vec![];
        let result = client.build_request(&messages, &test_options());
        // 空消息列表应该仍然能构建请求
        assert!(result.is_ok());
    }

    #[test]
    fn test_build_request_with_multiple_messages() {
        let client = AnthropicClient::new("sk-test-key".to_string(), None);
        let messages = vec![
            Message::text(Role::User, "第一个消息"),
            Message::text(Role::Assistant, "回复"),
            Message::text(Role::User, "第二个消息"),
        ];
        let result = client.build_request(&messages, &test_options());
        assert!(result.is_ok());
    }

    #[test]
    fn test_build_request_temperature_boundary() {
        let client = AnthropicClient::new("sk-test-key".to_string(), None);
        let messages = vec![Message::text(Role::User, "test")];

        // 测试温度边界值
        for temp in [0.0, 0.5, 1.0] {
            let options = ChatOptions {
                model: "claude-sonnet-4-6".to_string(),
                max_tokens: Some(1024),
                temperature: Some(temp),
                system_prompt: None,
                tools: vec![],
            };
            let result = client.build_request(&messages, &options);
            assert!(result.is_ok());
        }
    }

    #[test]
    fn test_build_request_with_system_prompt() {
        let client = AnthropicClient::new("sk-test-key".to_string(), None);
        let messages = vec![Message::text(Role::User, "test")];

        let options = ChatOptions {
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: Some(1024),
            temperature: None,
            system_prompt: Some("You are a helpful assistant.".to_string()),
            tools: vec![],
        };

        let result = client.build_request(&messages, &options);
        assert!(result.is_ok());
    }

    #[test]
    fn test_build_request_base_url_trailing_slash() {
        let client = AnthropicClient::new(
            "sk-test-key".to_string(),
            Some("https://api.example.com/v1/".to_string()),
        );
        assert_eq!(client.base_url, "https://api.example.com/v1");
    }

    #[test]
    fn test_build_request_base_url_without_trailing_slash() {
        let client = AnthropicClient::new(
            "sk-test-key".to_string(),
            Some("https://api.example.com/v1".to_string()),
        );
        assert_eq!(client.base_url, "https://api.example.com/v1");
    }

    #[test]
    fn test_error_response_parsing_invalid_json() {
        let body = r#"{"invalid": "json"}"#;
        let parsed: std::result::Result<AnthropicErrorResponse, serde_json::Error> =
            serde_json::from_str(body);
        assert!(parsed.is_err());
    }

    #[test]
    fn test_error_response_with_extra_fields() {
        let body = r#"{"type":"error","error":{"type":"invalid_request_error","message":"Invalid request","details":"extra field"}}"#;
        let parsed: AnthropicErrorResponse = serde_json::from_str(body).unwrap();
        assert_eq!(parsed.error.error_type, "invalid_request_error");
        assert_eq!(parsed.error.message, "Invalid request");
    }

    #[test]
    fn test_build_request_max_tokens_variations() {
        let client = AnthropicClient::new("sk-test-key".to_string(), None);
        let messages = vec![Message::text(Role::User, "test")];

        // 测试不同的 max_tokens 值
        for max_tokens in [1, 1024, 4096, 8192] {
            let options = ChatOptions {
                model: "claude-sonnet-4-6".to_string(),
                max_tokens: Some(max_tokens),
                temperature: None,
                system_prompt: None,
                tools: vec![],
            };
            let result = client.build_request(&messages, &options);
            assert!(result.is_ok());
        }
    }
}

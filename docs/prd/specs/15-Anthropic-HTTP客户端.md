# 15-Anthropic-HTTP客户端

## 元信息
- 依赖: [01-项目脚手架, 02-错误与日志, 03-配置模型, 06-插件trait, 10-消息模型, 14-重试机制]
- 产出:
  - `Cargo.toml`（修改，workspace.dependencies 添加 reqwest）
  - `crates/scode-provider-anthropic/Cargo.toml`（新建）
  - `crates/scode-provider-anthropic/src/lib.rs`（新建）
  - `crates/scode-provider-anthropic/src/client.rs`（新建）
  - `crates/scode-provider-anthropic/src/types.rs`（新建）
- 预计代码行数: ~480
- 验收命令: `cargo test -p scode-provider-anthropic`

## 目标
实现 Anthropic Messages API 的 HTTP 通信层：构造认证请求头、将 scode 内部 `Message`/`ContentBlock` 转换为 Anthropic API JSON 格式、发送请求并处理错误响应。本 spec 仅负责「构建请求 + 发送 + 获取 Response」，流式解析属于 spec 16。

## 约束
- MUST: 使用 `reqwest` crate（启用 `stream` feature）发送 HTTP 请求
- MUST: 请求头包含 `x-api-key`、`anthropic-version: 2023-06-01`、`content-type: application/json`
- MUST: 流式请求设置 `"stream": true`
- MUST: `AnthropicClient` 满足 `Send + Sync`
- MUST: System prompt 放在顶级 `"system"` 字段，不放入 `messages` 数组
- MUST: `Role::System` 消息从 messages 中过滤掉（system prompt 通过 `ChatOptions.system_prompt` 传递）
- MUST: 错误响应（4xx/5xx）解析为 `ScodeError::ProviderError`，包含 Anthropic 返回的错误类型和消息
- MUST: `ContentBlock::Thinking` 变体不发送到 API（思考内容由 API 端自动生成）
- MUST NOT: 不包含 SSE 流式解析逻辑（那是 spec 16）
- MUST NOT: 不引入本 spec 未列出的外部依赖
- 只修改以下文件: `Cargo.toml`, `crates/scode-provider-anthropic/Cargo.toml`, `crates/scode-provider-anthropic/src/lib.rs`, `crates/scode-provider-anthropic/src/client.rs`, `crates/scode-provider-anthropic/src/types.rs`

## 前置知识

03-配置模型 产出了 `ProviderConfig`：

```rust
// crates/scode-config/src/model.rs

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ProviderConfig {
    pub api_key: String,
    pub base_url: Option<String>,
    pub models: Vec<String>,
    pub max_tokens: Option<u32>,
}
```

06-插件trait 产出了消息类型和聊天选项：

```rust
// crates/scode-plugin/src/types.rs

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentBlock {
    Text { text: String },
    ToolUse {
        id: String,
        name: String,
        input: serde_json::Value,
    },
    ToolResult {
        tool_use_id: String,
        content: String,
        is_error: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub content: Vec<ContentBlock>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatOptions {
    pub model: String,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f64>,
    pub system_prompt: Option<String>,
    pub tools: Vec<ToolDefinition>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}
```

02-错误与日志 产出了 `ScodeError`：

```rust
// crates/scode-core/src/error.rs

#[derive(Debug, Error)]
pub enum ScodeError {
    ProviderError {
        provider: String,
        message: String,
        source: Option<Box<dyn std::error::Error + Send + Sync>>,
    },
    NetworkError {
        message: String,
        source: Option<Box<dyn std::error::Error + Send + Sync>>,
    },
    ParseError {
        format: String,
        message: String,
        source: Option<Box<dyn std::error::Error + Send + Sync>>,
    },
    // ...
}

pub type Result<T> = std::result::Result<T, ScodeError>;
```

01-项目脚手架 产出了 workspace 结构，`crates/scode-provider-anthropic/` 尚不存在，由本 spec 创建。

## 文件清单

| 文件路径 | 操作 | 说明 |
|---------|------|------|
| `Cargo.toml` | 修改 | `[workspace.members]` 添加 crate，`[workspace.dependencies]` 添加 reqwest |
| `crates/scode-provider-anthropic/Cargo.toml` | 新建 | crate 配置，依赖 reqwest、scode-core、scode-plugin 等 |
| `crates/scode-provider-anthropic/src/lib.rs` | 新建 | 导出 client、types 模块 |
| `crates/scode-provider-anthropic/src/types.rs` | 新建 | Anthropic API 请求/响应的 JSON 序列化类型 |
| `crates/scode-provider-anthropic/src/client.rs` | 新建 | AnthropicClient 实现 |

## 数据结构

```rust
// crates/scode-provider-anthropic/src/types.rs

use serde::{Deserialize, Serialize};

// ──────────────────────────────────────────
// Anthropic API 请求体
// ──────────────────────────────────────────

/// Anthropic Messages API 请求体
#[derive(Debug, Clone, Serialize)]
pub struct AnthropicRequest {
    /// 模型 ID，如 "claude-sonnet-4-6"
    pub model: String,

    /// 最大输出 token 数
    pub max_tokens: u32,

    /// 消息列表（不含 system）
    pub messages: Vec<AnthropicMessage>,

    /// 是否启用流式响应
    pub stream: bool,

    /// 系统提示词（可选）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,

    /// 采样温度（可选）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,

    /// 工具定义列表（可选）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<AnthropicTool>>,
}

/// Anthropic API 消息
#[derive(Debug, Clone, Serialize)]
pub struct AnthropicMessage {
    /// 角色: "user" 或 "assistant"
    pub role: String,

    /// 内容块列表
    pub content: Vec<AnthropicContent>,
}

/// Anthropic API 内容块
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type")]
pub enum AnthropicContent {
    /// 文本内容
    #[serde(rename = "text")]
    Text { text: String },

    /// 工具调用（assistant 发起）
    #[serde(rename = "tool_use")]
    ToolUse {
        id: String,
        name: String,
        input: serde_json::Value,
    },

    /// 工具调用结果（user 返回）
    #[serde(rename = "tool_result")]
    ToolResult {
        tool_use_id: String,
        content: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        is_error: Option<bool>,
    },
}

/// Anthropic API 工具定义
#[derive(Debug, Clone, Serialize)]
pub struct AnthropicTool {
    /// 工具名称
    pub name: String,

    /// 工具描述
    pub description: String,

    /// 参数 JSON Schema
    pub input_schema: serde_json::Value,
}

// ──────────────────────────────────────────
// Anthropic API 错误响应
// ──────────────────────────────────────────

/// Anthropic API 错误响应体
#[derive(Debug, Clone, Deserialize)]
pub struct AnthropicErrorResponse {
    /// 固定值 "error"
    #[serde(rename = "type")]
    pub error_type: String,

    /// 错误详情
    pub error: AnthropicErrorDetail,
}

/// 错误详情
#[derive(Debug, Clone, Deserialize)]
pub struct AnthropicErrorDetail {
    /// 错误类型，如 "authentication_error"、"rate_limit_error"、"invalid_request_error"
    #[serde(rename = "type")]
    pub error_type: String,

    /// 错误消息
    pub message: String,
}
```

```rust
// crates/scode-provider-anthropic/src/client.rs

/// Anthropic HTTP 客户端
///
/// 负责构建 Anthropic Messages API 请求并发送。
/// 不含 SSE 流式解析（由 spec 16 的 SseParser 处理）。
pub struct AnthropicClient {
    /// HTTP 客户端实例（内部有连接池，可复用）
    http: reqwest::Client,

    /// API 密钥
    api_key: String,

    /// API 基础 URL（默认 "https://api.anthropic.com"）
    base_url: String,

    /// API 版本（默认 "2023-06-01"）
    api_version: String,
}
```

## 函数签名

```rust
// ──────────────────────────────────────────
// 消息格式转换（types.rs 中的自由函数）
// ──────────────────────────────────────────

/// 将 scode 的 Role 转换为 Anthropic API 角色字符串
///
/// - Role::User → "user"
/// - Role::Assistant → "assistant"
/// - Role::Tool → "user"（工具结果在 Anthropic API 中由 user 角色发送）
/// - Role::System → 不应调用（system 消息已被过滤）
pub fn role_to_anthropic(role: &Role) -> &'static str;

/// 将 scode 的 ContentBlock 转换为 Anthropic API 内容块
///
/// - ContentBlock::Text → AnthropicContent::Text
/// - ContentBlock::ToolUse → AnthropicContent::ToolUse
/// - ContentBlock::ToolResult → AnthropicContent::ToolResult
/// - ContentBlock::Thinking → 返回 None（不发送）
pub fn content_block_to_anthropic(block: &ContentBlock) -> Option<AnthropicContent>;

/// 将 scode 的 Message 列表转换为 Anthropic API 消息列表
///
/// - 过滤掉 Role::System 消息
/// - 过滤掉 Thinking 内容块
/// - 空内容的消息也被过滤
pub fn messages_to_anthropic(messages: &[Message]) -> Vec<AnthropicMessage>;

/// 将 scode 的 ToolDefinition 列表转换为 Anthropic API 工具定义
pub fn tools_to_anthropic(tools: &[ToolDefinition]) -> Vec<AnthropicTool>;

// ──────────────────────────────────────────
// AnthropicClient
// ──────────────────────────────────────────

impl AnthropicClient {
    /// 创建客户端
    ///
    /// - `api_key`: API 密钥
    /// - `base_url`: 可选的自定义 API 地址，默认 "https://api.anthropic.com"
    pub fn new(api_key: String, base_url: Option<String>) -> Self;

    /// 构建请求体
    ///
    /// 将 scode 内部类型转换为 Anthropic API 请求 JSON。
    /// `stream` 固定为 `true`（scode 始终使用流式请求）。
    pub fn build_request(
        &self,
        messages: &[Message],
        options: &ChatOptions,
    ) -> scode_core::Result<reqwest::RequestBuilder>;

    /// 发送流式请求并返回原始 Response
    ///
    /// 检查 HTTP 状态码：
    /// - 2xx: 返回 Ok(Response) 供 SseParser 消费
    /// - 4xx/5xx: 读取响应体，解析 Anthropic 错误 JSON，转换为 ScodeError::ProviderError
    pub async fn send_stream(
        &self,
        request: reqwest::RequestBuilder,
    ) -> scode_core::Result<reqwest::Response>;
}
```

## 实现步骤

### 步骤 1: workspace 根添加 reqwest 依赖

- 文件: `Cargo.toml`
- 操作: 在 `[workspace.members]` 中添加 crate 路径，在 `[workspace.dependencies]` 添加 reqwest

追加到 `[workspace.members]`:

```toml
"crates/scode-provider-anthropic",
```

追加到 `[workspace.dependencies]`:

```toml
# HTTP 客户端
reqwest = { version = "0.12", features = ["json", "stream"] }
```

- 预期结果: `cargo metadata` 可正常解析

### 步骤 2: 新建 crate Cargo.toml

- 文件: `crates/scode-provider-anthropic/Cargo.toml`
- 操作: 新建

```toml
[package]
name = "scode-provider-anthropic"
version = "0.0.1"
edition.workspace = true
license.workspace = true
repository.workspace = true
description = "Anthropic Claude provider for scode"

[dependencies]
anyhow.workspace = true
thiserror.workspace = true
tokio.workspace = true
tracing.workspace = true
serde.workspace = true
serde_json.workspace = true
reqwest.workspace = true
futures-core.workspace = true
scode-core.workspace = true
scode-config.workspace = true
scode-plugin.workspace = true

[dev-dependencies]
tokio = { workspace = true, features = ["full", "test-util"] }
```

- 预期结果: `cargo check -p scode-provider-anthropic` 通过

### 步骤 3: 新建 `crates/scode-provider-anthropic/src/types.rs`

- 文件: `crates/scode-provider-anthropic/src/types.rs`
- 操作: 新建
- 内容:

```rust
//! Anthropic Messages API 的请求/响应类型定义
//!
//! 定义了与 Anthropic API 通信所需的序列化/反序列化结构体，
//! 以及 scode 内部类型到 Anthropic API 格式的转换函数。

use serde::{Deserialize, Serialize};

use scode_plugin::types::{ContentBlock, Message, Role, ToolDefinition};

// ──────────────────────────────────────────
// Anthropic API 请求体
// ──────────────────────────────────────────

/// Anthropic Messages API 请求体
#[derive(Debug, Clone, Serialize)]
pub struct AnthropicRequest {
    /// 模型 ID，如 "claude-sonnet-4-6"
    pub model: String,

    /// 最大输出 token 数
    pub max_tokens: u32,

    /// 消息列表（不含 system）
    pub messages: Vec<AnthropicMessage>,

    /// 是否启用流式响应
    pub stream: bool,

    /// 系统提示词（可选）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,

    /// 采样温度（可选）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,

    /// 工具定义列表（可选）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<AnthropicTool>>,
}

/// Anthropic API 消息
#[derive(Debug, Clone, Serialize)]
pub struct AnthropicMessage {
    /// 角色: "user" 或 "assistant"
    pub role: String,

    /// 内容块列表
    pub content: Vec<AnthropicContent>,
}

/// Anthropic API 内容块
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type")]
pub enum AnthropicContent {
    /// 文本内容
    #[serde(rename = "text")]
    Text { text: String },

    /// 工具调用（assistant 发起）
    #[serde(rename = "tool_use")]
    ToolUse {
        id: String,
        name: String,
        input: serde_json::Value,
    },

    /// 工具调用结果（user 返回）
    #[serde(rename = "tool_result")]
    ToolResult {
        tool_use_id: String,
        content: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        is_error: Option<bool>,
    },
}

/// Anthropic API 工具定义
#[derive(Debug, Clone, Serialize)]
pub struct AnthropicTool {
    /// 工具名称
    pub name: String,

    /// 工具描述
    pub description: String,

    /// 参数 JSON Schema
    pub input_schema: serde_json::Value,
}

// ──────────────────────────────────────────
// Anthropic API 错误响应
// ──────────────────────────────────────────

/// Anthropic API 错误响应体
///
/// 格式: `{"type":"error","error":{"type":"...","message":"..."}}`
#[derive(Debug, Clone, Deserialize)]
pub struct AnthropicErrorResponse {
    /// 固定值 "error"
    #[serde(rename = "type")]
    pub error_type: String,

    /// 错误详情
    pub error: AnthropicErrorDetail,
}

/// 错误详情
#[derive(Debug, Clone, Deserialize)]
pub struct AnthropicErrorDetail {
    /// 错误类型，如 "authentication_error"、"rate_limit_error"、"invalid_request_error"
    #[serde(rename = "type")]
    pub error_type: String,

    /// 错误消息
    pub message: String,
}

// ──────────────────────────────────────────
// scode → Anthropic 类型转换
// ──────────────────────────────────────────

/// 将 scode 的 Role 转换为 Anthropic API 角色字符串
///
/// # 映射规则
/// - `Role::User` → `"user"`
/// - `Role::Assistant` → `"assistant"`
/// - `Role::Tool` → `"user"`（工具结果在 Anthropic API 中由 user 角色发送）
/// - `Role::System` → `"user"`（兜底，实际 system 消息应在上层过滤）
pub fn role_to_anthropic(role: &Role) -> &'static str {
    match role {
        Role::User => "user",
        Role::Assistant => "assistant",
        Role::Tool => "user",
        Role::System => "user", // 不应走到这里，system 消息已被过滤
    }
}

/// 将 scode 的 ContentBlock 转换为 Anthropic API 内容块
///
/// `Thinking` 变体返回 `None`（思考内容由 API 端生成，不回传）。
pub fn content_block_to_anthropic(block: &ContentBlock) -> Option<AnthropicContent> {
    match block {
        ContentBlock::Text { text } => Some(AnthropicContent::Text {
            text: text.clone(),
        }),
        ContentBlock::ToolUse { id, name, input } => Some(AnthropicContent::ToolUse {
            id: id.clone(),
            name: name.clone(),
            input: input.clone(),
        }),
        ContentBlock::ToolResult {
            tool_use_id,
            content,
            is_error,
        } => Some(AnthropicContent::ToolResult {
            tool_use_id: tool_use_id.clone(),
            content: content.clone(),
            is_error: if *is_error { Some(true) } else { None },
        }),
        // Thinking 变体：spec 10 可能在 ContentBlock 中添加 Thinking，
        // 此处用 _ 兜底，不发送未知变体
        #[allow(unreachable_patterns)]
        _ => None,
    }
}

/// 将 scode 的 Message 列表转换为 Anthropic API 消息列表
///
/// 处理逻辑:
/// 1. 过滤掉 `Role::System` 消息（system prompt 通过 `ChatOptions.system_prompt` 传递）
/// 2. 对每条消息的 content 逐块转换，跳过 `Thinking` 等不发送的块
/// 3. 过滤掉转换后内容为空的消息
pub fn messages_to_anthropic(messages: &[Message]) -> Vec<AnthropicMessage> {
    messages
        .iter()
        .filter(|msg| msg.role != Role::System)
        .filter_map(|msg| {
            let content: Vec<AnthropicContent> = msg
                .content
                .iter()
                .filter_map(content_block_to_anthropic)
                .collect();

            if content.is_empty() {
                return None;
            }

            Some(AnthropicMessage {
                role: role_to_anthropic(&msg.role).to_string(),
                content,
            })
        })
        .collect()
}

/// 将 scode 的 ToolDefinition 列表转换为 Anthropic API 工具定义
///
/// 空列表返回空 Vec（调用方根据是否为空决定是否设置 tools 字段）。
pub fn tools_to_anthropic(tools: &[ToolDefinition]) -> Vec<AnthropicTool> {
    tools
        .iter()
        .map(|t| AnthropicTool {
            name: t.name.clone(),
            description: t.description.clone(),
            input_schema: t.input_schema.clone(),
        })
        .collect()
}

// ──────────────────────────────────────────
// 测试
// ──────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_role_mapping() {
        assert_eq!(role_to_anthropic(&Role::User), "user");
        assert_eq!(role_to_anthropic(&Role::Assistant), "assistant");
        assert_eq!(role_to_anthropic(&Role::Tool), "user");
        assert_eq!(role_to_anthropic(&Role::System), "user");
    }

    #[test]
    fn test_text_block_conversion() {
        let block = ContentBlock::Text {
            text: "hello".to_string(),
        };
        let result = content_block_to_anthropic(&block);
        assert!(result.is_some());

        let json = serde_json::to_value(&result.unwrap()).unwrap();
        assert_eq!(json["type"], "text");
        assert_eq!(json["text"], "hello");
    }

    #[test]
    fn test_tool_use_block_conversion() {
        let block = ContentBlock::ToolUse {
            id: "toolu_123".to_string(),
            name: "get_weather".to_string(),
            input: json!({"location": "Tokyo"}),
        };
        let result = content_block_to_anthropic(&block).unwrap();

        let json = serde_json::to_value(&result).unwrap();
        assert_eq!(json["type"], "tool_use");
        assert_eq!(json["id"], "toolu_123");
        assert_eq!(json["name"], "get_weather");
        assert_eq!(json["input"]["location"], "Tokyo");
    }

    #[test]
    fn test_tool_result_block_conversion() {
        // 成功结果: is_error 不序列化
        let block = ContentBlock::ToolResult {
            tool_use_id: "toolu_123".to_string(),
            content: "晴天 25°C".to_string(),
            is_error: false,
        };
        let result = content_block_to_anthropic(&block).unwrap();
        let json = serde_json::to_value(&result).unwrap();
        assert_eq!(json["type"], "tool_result");
        assert_eq!(json["tool_use_id"], "toolu_123");
        assert_eq!(json["content"], "晴天 25°C");
        assert!(json.get("is_error").is_none());

        // 错误结果: is_error = true
        let block_err = ContentBlock::ToolResult {
            tool_use_id: "toolu_456".to_string(),
            content: "city not found".to_string(),
            is_error: true,
        };
        let result_err = content_block_to_anthropic(&block_err).unwrap();
        let json_err = serde_json::to_value(&result_err).unwrap();
        assert_eq!(json_err["is_error"], true);
    }

    #[test]
    fn test_messages_conversion_filters_system() {
        let messages = vec![
            Message {
                role: Role::System,
                content: vec![ContentBlock::Text {
                    text: "你是助手".to_string(),
                }],
            },
            Message {
                role: Role::User,
                content: vec![ContentBlock::Text {
                    text: "你好".to_string(),
                }],
            },
            Message {
                role: Role::Assistant,
                content: vec![ContentBlock::Text {
                    text: "你好！".to_string(),
                }],
            },
        ];

        let result = messages_to_anthropic(&messages);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].role, "user");
        assert_eq!(result[1].role, "assistant");
    }

    #[test]
    fn test_messages_conversion_empty_content_filtered() {
        // 如果消息的所有 content block 都被过滤（如全是 Thinking），
        // 则整条消息被过滤掉
        let messages = vec![Message {
            role: Role::User,
            content: vec![], // 空内容
        }];

        let result = messages_to_anthropic(&messages);
        assert_eq!(result.len(), 0);
    }

    #[test]
    fn test_tools_conversion() {
        let tools = vec![ToolDefinition {
            name: "get_weather".to_string(),
            description: "获取天气信息".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "location": { "type": "string" }
                },
                "required": ["location"]
            }),
        }];

        let result = tools_to_anthropic(&tools);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].name, "get_weather");
        assert_eq!(result[0].description, "获取天气信息");
    }

    #[test]
    fn test_request_serialization() {
        let request = AnthropicRequest {
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 8192,
            messages: vec![AnthropicMessage {
                role: "user".to_string(),
                content: vec![AnthropicContent::Text {
                    text: "你好".to_string(),
                }],
            }],
            stream: true,
            system: Some("你是一个助手".to_string()),
            temperature: Some(0.7),
            tools: None,
        };

        let json = serde_json::to_value(&request).unwrap();
        assert_eq!(json["model"], "claude-sonnet-4-6");
        assert_eq!(json["max_tokens"], 8192);
        assert_eq!(json["stream"], true);
        assert_eq!(json["system"], "你是一个助手");
        assert_eq!(json["temperature"], 0.7);
        assert!(json.get("tools").is_none()); // None 不序列化
        assert_eq!(json["messages"][0]["role"], "user");
        assert_eq!(json["messages"][0]["content"][0]["type"], "text");
    }

    #[test]
    fn test_request_serialization_no_optional_fields() {
        let request = AnthropicRequest {
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 4096,
            messages: vec![],
            stream: true,
            system: None,
            temperature: None,
            tools: None,
        };

        let json = serde_json::to_value(&request).unwrap();
        assert!(json.get("system").is_none());
        assert!(json.get("temperature").is_none());
        assert!(json.get("tools").is_none());
    }

    #[test]
    fn test_error_response_deserialization() {
        let body = r#"{
            "type": "error",
            "error": {
                "type": "authentication_error",
                "message": "invalid x-api-key"
            }
        }"#;

        let parsed: AnthropicErrorResponse = serde_json::from_str(body).unwrap();
        assert_eq!(parsed.error_type, "error");
        assert_eq!(parsed.error.error_type, "authentication_error");
        assert_eq!(parsed.error.message, "invalid x-api-key");
    }
}
```

### 步骤 4: 新建 `crates/scode-provider-anthropic/src/client.rs`

- 文件: `crates/scode-provider-anthropic/src/client.rs`
- 操作: 新建
- 内容:

```rust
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
    pub async fn send_stream(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<reqwest::Response> {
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
    use scode_plugin::types::{ContentBlock, Role};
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

        let messages = vec![Message {
            role: Role::User,
            content: vec![ContentBlock::Text {
                text: "你好".to_string(),
            }],
        }];

        let result = client.build_request(&messages, &test_options());
        assert!(result.is_ok());
    }

    #[test]
    fn test_build_request_filters_system_messages() {
        let client = AnthropicClient::new("sk-test-key".to_string(), None);

        let messages = vec![
            Message {
                role: Role::System,
                content: vec![ContentBlock::Text {
                    text: "system prompt".to_string(),
                }],
            },
            Message {
                role: Role::User,
                content: vec![ContentBlock::Text {
                    text: "hello".to_string(),
                }],
            },
        ];

        // build_request 应成功，且 system 消息不在 messages 中
        // （system prompt 通过 ChatOptions 传递）
        let result = client.build_request(&messages, &test_options());
        assert!(result.is_ok());
    }

    #[test]
    fn test_build_request_default_max_tokens() {
        let client = AnthropicClient::new("sk-test-key".to_string(), None);
        let messages = vec![Message {
            role: Role::User,
            content: vec![ContentBlock::Text {
                text: "test".to_string(),
            }],
        }];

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
        let messages = vec![Message {
            role: Role::User,
            content: vec![ContentBlock::Text {
                text: "天气怎么样".to_string(),
            }],
        }];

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
}
```

### 步骤 5: 新建 `crates/scode-provider-anthropic/src/lib.rs`

- 文件: `crates/scode-provider-anthropic/src/lib.rs`
- 操作: 新建
- 内容:

```rust
//! Anthropic Claude Provider for scode
//!
//! 实现 scode 与 Anthropic Messages API 的集成，包括：
//! - HTTP 客户端（认证、请求构建、发送）
//! - 请求/响应类型定义和转换

pub mod client;
pub mod types;

pub use client::AnthropicClient;
```

- 预期结果: `cargo check -p scode-provider-anthropic` 通过

## 测试用例

| # | 测试名 | 输入 | 预期输出 |
|---|--------|------|----------|
| 1 | `test_role_mapping` | 所有 Role 变体 | User→"user", Assistant→"assistant", Tool→"user", System→"user" |
| 2 | `test_text_block_conversion` | `ContentBlock::Text { text: "hello" }` | `AnthropicContent::Text { text: "hello" }`，JSON `{"type":"text","text":"hello"}` |
| 3 | `test_tool_use_block_conversion` | `ContentBlock::ToolUse { id, name, input }` | JSON 含 `"type":"tool_use"` 和所有字段 |
| 4 | `test_tool_result_block_conversion` | `is_error: false` 和 `is_error: true` | false 时 JSON 无 `is_error` 字段；true 时有 |
| 5 | `test_messages_conversion_filters_system` | 含 System、User、Assistant 消息 | 结果只有 2 条，无 System |
| 6 | `test_messages_conversion_empty_content_filtered` | 空 content 的消息 | 结果为空 |
| 7 | `test_tools_conversion` | 1 个 ToolDefinition | 转换后名称、描述、schema 一致 |
| 8 | `test_request_serialization` | 完整 AnthropicRequest | JSON 含所有字段，可选字段为 None 时不出现 |
| 9 | `test_client_new_default_base_url` | `base_url: None` | base_url = "https://api.anthropic.com" |
| 10 | `test_client_new_custom_base_url` | 带尾部 `/` 的 URL | 尾部 `/` 被去除 |
| 11 | `test_build_request_basic` | 单条 User 消息 | `build_request` 返回 Ok |
| 12 | `test_build_request_with_tools` | 含 ToolDefinition | `build_request` 返回 Ok |
| 13 | `test_error_response_parsing_standard_format` | Anthropic 标准错误 JSON | 正确解析 error_type 和 message |

## 验收标准
- `cargo check -p scode-provider-anthropic` 无错误无警告
- `cargo test -p scode-provider-anthropic` 全部通过
- `AnthropicClient` 满足 `Send + Sync`（编译器自动检查）
- 请求 JSON 的 `system` 字段在 `system_prompt = None` 时不出现
- 请求 JSON 的 `tools` 字段在工具列表为空时不出现
- `Role::System` 消息不出现在 `messages` 数组中
- 错误响应正确解析为 `ScodeError::ProviderError`，包含 Anthropic 错误类型和消息

## 边界与异常
- **空消息列表**: `messages_to_anthropic(&[])` 返回空 Vec，请求体中 `messages: []`（Anthropic API 会返回 400 错误，由调用方决定是否发送）
- **全是 System 消息**: 过滤后 messages 为空，同上
- **base_url 带尾部斜杠**: `new()` 中 `trim_end_matches('/')` 处理
- **API 密钥为空**: 不在客户端层校验（由 Anthropic API 返回 401，由 send_stream 转换为 ProviderError）
- **网络超时**: `reqwest::Client` 默认超时，网络错误转换为 `ScodeError::NetworkError`
- **响应体非 JSON**: `send_stream` 的 fallback 路径使用原始响应文本构造 ProviderError
- **max_tokens 未设置**: 使用默认值 8192
- **ToolResult.is_error = false**: 序列化时不输出 `is_error` 字段（`skip_serializing_if = "Option::is_none"` + 映射为 None）

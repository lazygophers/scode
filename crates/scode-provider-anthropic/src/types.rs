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
/// # 映射规则
/// - `ContentBlock::Text { text }` → `AnthropicContent::Text { text }`
/// - `ContentBlock::ToolUse { id, name, input }` → `AnthropicContent::ToolUse { id, name, input }`
/// - `ContentBlock::ToolResult { tool_use_id, content, is_error }` → `AnthropicContent::ToolResult { tool_use_id, content, is_error }`
pub fn content_block_to_anthropic(block: &ContentBlock) -> Option<AnthropicContent> {
    match block {
        ContentBlock::Text { text } => Some(AnthropicContent::Text { text: text.clone() }),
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
    }
}

/// 将 scode 的 Message 列表转换为 Anthropic API 消息列表
///
/// # 转换规则
/// 1. 过滤掉 `Role::System` 消息（system prompt 通过 `system` 字段传递）
/// 2. 过滤掉转换后 `content` 为空的消息
/// 3. 将 `Role` 转换为 Anthropic API 角色字符串
/// 4. 将 `ContentBlock` 列表转换为 `AnthropicContent` 列表
pub fn messages_to_anthropic(messages: &[Message]) -> Vec<AnthropicMessage> {
    messages
        .iter()
        .filter(|msg| msg.role != Role::System) // 过滤 system 消息
        .filter_map(|msg| {
            // 转换内容块
            let content: Vec<AnthropicContent> = msg
                .content
                .iter()
                .filter_map(content_block_to_anthropic)
                .collect();

            // 过滤空内容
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

/// 将 scode 的 ToolDefinition 列表转换为 Anthropic API 工具定义列表
///
/// # 转换规则
/// 直接复制 `name`、`description`、`input_schema` 字段
pub fn tools_to_anthropic(tools: &[ToolDefinition]) -> Vec<AnthropicTool> {
    tools
        .iter()
        .map(|tool| AnthropicTool {
            name: tool.name.clone(),
            description: tool.description.clone(),
            input_schema: tool.input_schema.clone(),
        })
        .collect()
}

// ──────────────────────────────────────────
// 测试
// ──────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use scode_plugin::types::Role;
    use serde_json::json;

    // ── 测试 1: Role 映射 ──

    #[test]
    fn test_role_mapping() {
        assert_eq!(role_to_anthropic(&Role::User), "user");
        assert_eq!(role_to_anthropic(&Role::Assistant), "assistant");
        assert_eq!(role_to_anthropic(&Role::Tool), "user");
        assert_eq!(role_to_anthropic(&Role::System), "user");
    }

    // ── 测试 2: 文本块转换 ──

    #[test]
    fn test_text_block_conversion() {
        let block = ContentBlock::Text {
            text: "hello".to_string(),
        };
        let converted = content_block_to_anthropic(&block);
        assert!(converted.is_some());

        // 验证 JSON 序列化
        let json = serde_json::to_string(&converted.as_ref().unwrap()).unwrap();
        assert!(json.contains(r#"type":"text""#));
        assert!(json.contains(r#"text":"hello""#));

        // 验证枚举变体
        match converted.as_ref().unwrap() {
            AnthropicContent::Text { text } => assert_eq!(text, "hello"),
            _ => panic!("expected Text variant"),
        }
    }

    // ── 测试 3: 工具调用块转换 ──

    #[test]
    fn test_tool_use_block_conversion() {
        let block = ContentBlock::ToolUse {
            id: "tool_123".to_string(),
            name: "search".to_string(),
            input: json!({"query": "test"}),
        };
        let converted = content_block_to_anthropic(&block);
        assert!(converted.is_some());

        // 验证 JSON 序列化包含所有字段
        let json_val = serde_json::to_value(converted.unwrap()).unwrap();
        assert_eq!(json_val["type"], "tool_use");
        assert_eq!(json_val["id"], "tool_123");
        assert_eq!(json_val["name"], "search");
        assert_eq!(json_val["input"]["query"], "test");
    }

    // ── 测试 4: 工具结果块转换 ──

    #[test]
    fn test_tool_result_block_conversion() {
        // 测试 is_error = false（不输出 is_error 字段）
        let block_ok = ContentBlock::ToolResult {
            tool_use_id: "tool_123".to_string(),
            content: "success".to_string(),
            is_error: false,
        };
        let converted_ok = content_block_to_anthropic(&block_ok).unwrap();
        let json_ok = serde_json::to_value(&converted_ok).unwrap();
        assert_eq!(json_ok["type"], "tool_result");
        assert!(json_ok.get("is_error").is_none()); // false 时不输出

        // 测试 is_error = true（输出 is_error: true）
        let block_err = ContentBlock::ToolResult {
            tool_use_id: "tool_123".to_string(),
            content: "error".to_string(),
            is_error: true,
        };
        let converted_err = content_block_to_anthropic(&block_err).unwrap();
        let json_err = serde_json::to_value(&converted_err).unwrap();
        assert_eq!(json_err["is_error"], true);
    }

    // ── 测试 5: 消息转换过滤 system 消息 ──

    #[test]
    fn test_messages_conversion_filters_system() {
        use scode_plugin::Message;
        use std::collections::HashMap;

        let messages = vec![
            Message {
                id: "1".to_string(),
                role: Role::System,
                content: vec![ContentBlock::Text {
                    text: "system prompt".to_string(),
                }],
                timestamp: chrono::Utc::now(),
                metadata: HashMap::new(),
            },
            Message {
                id: "2".to_string(),
                role: Role::User,
                content: vec![ContentBlock::Text {
                    text: "hello".to_string(),
                }],
                timestamp: chrono::Utc::now(),
                metadata: HashMap::new(),
            },
            Message {
                id: "3".to_string(),
                role: Role::Assistant,
                content: vec![ContentBlock::Text {
                    text: "hi".to_string(),
                }],
                timestamp: chrono::Utc::now(),
                metadata: HashMap::new(),
            },
        ];

        let result = messages_to_anthropic(&messages);
        // System 消息应被过滤，只保留 User 和 Assistant
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].role, "user");
        assert_eq!(result[1].role, "assistant");
    }

    // ── 测试 6: 空内容消息过滤 ──

    #[test]
    fn test_messages_conversion_empty_content_filtered() {
        use scode_plugin::Message;

        // 空消息列表
        let messages: Vec<Message> = vec![];

        let result = messages_to_anthropic(&messages);
        // 应返回空列表
        assert!(result.is_empty());
    }

    // ── 测试 7: 工具转换 ──

    #[test]
    fn test_tools_conversion() {
        let tools = vec![ToolDefinition {
            name: "get_weather".to_string(),
            description: "获取天气".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "location": { "type": "string" }
                }
            }),
        }];

        let result = tools_to_anthropic(&tools);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].name, "get_weather");
        assert_eq!(result[0].description, "获取天气");
        assert_eq!(result[0].input_schema["type"], "object");
    }

    // ── 测试 8: 请求序列化 ──

    #[test]
    fn test_request_serialization() {
        let request = AnthropicRequest {
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: 1024,
            messages: vec![AnthropicMessage {
                role: "user".to_string(),
                content: vec![AnthropicContent::Text {
                    text: "hello".to_string(),
                }],
            }],
            stream: true,
            system: Some("system prompt".to_string()),
            temperature: Some(0.7),
            tools: None,
        };

        let json_val = serde_json::to_value(&request).unwrap();
        assert_eq!(json_val["model"], "claude-sonnet-4-6");
        assert_eq!(json_val["max_tokens"], 1024);
        assert_eq!(json_val["stream"], true);
        assert_eq!(json_val["system"], "system prompt");
        assert_eq!(json_val["temperature"], 0.7);
        // tools 为 None 时不输出
        assert!(json_val.get("tools").is_none());
    }
}

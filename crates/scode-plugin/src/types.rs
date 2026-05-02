//! scode 插件系统类型定义
//!
//! 定义插件元数据、消息、流式事件、工具、渲染等类型。
//! 不包含 trait 定义（见 traits.rs）和插件注册表（见 spec 07）。

use serde::{Deserialize, Serialize};

// ──────────────────────────────────────────
// 插件类型枚举
// ──────────────────────────────────────────

/// 插件类型分类
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginType {
    /// LLM 服务适配器（如 Anthropic、OpenAI）
    LlmProvider,
    /// 工具（文件编辑、Shell 等）
    Tool,
    /// 渲染器（Markdown、Plain text 等）
    Renderer,
    /// 知识源
    Knowledge,
    /// 通用扩展
    Extension,
}

// ──────────────────────────────────────────
// 插件元数据
// ──────────────────────────────────────────

/// 插件元数据，描述插件的基本信息
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginMetadata {
    /// 唯一标识，如 "provider-anthropic"
    pub name: String,
    /// 语义化版本号，如 "0.1.0"
    pub version: String,
    /// 插件类型
    pub plugin_type: PluginType,
    /// 人类可读的描述
    pub description: String,
    /// 作者
    pub author: String,
    /// 依赖的其他插件名称列表
    pub dependencies: Vec<String>,
}

// ──────────────────────────────────────────
// 健康状态
// ──────────────────────────────────────────

/// 插件运行时健康状态
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HealthStatus {
    /// 运行正常
    Healthy,
    /// 降级运行（含原因描述）
    Degraded(String),
    /// 不健康（含原因描述）
    Unhealthy(String),
}

// ──────────────────────────────────────────
// 消息类型（简单版本，spec 10 细化）
// ──────────────────────────────────────────

/// 消息角色
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// 系统消息
    System,
    /// 用户消息
    User,
    /// 助手消息
    Assistant,
    /// 工具调用结果
    Tool,
}

/// 消息内容块（简单版本，spec 10 细化）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentBlock {
    /// 文本内容
    Text { text: String },
    /// 工具调用（助手发起）
    ToolUse {
        id: String,
        name: String,
        input: serde_json::Value,
    },
    /// 工具调用结果（用户/工具返回）
    ToolResult {
        tool_use_id: String,
        content: String,
        is_error: bool,
    },
}

/// 单条消息
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    /// 消息角色
    pub role: Role,
    /// 消息内容（支持多块，如文本 + 工具调用）
    pub content: Vec<ContentBlock>,
}

impl Message {
    /// 创建纯文本消息的便捷方法
    pub fn text(role: Role, text: impl Into<String>) -> Self {
        Self {
            role,
            content: vec![ContentBlock::Text { text: text.into() }],
        }
    }
}

// ──────────────────────────────────────────
// LLM 相关类型
// ──────────────────────────────────────────

/// 流式事件
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StreamEvent {
    /// 文本增量
    TextDelta { text: String },
    /// 工具调用开始
    ToolCallStart { id: String, name: String },
    /// 工具调用参数增量
    ToolCallDelta { id: String, args_delta: String },
    /// 工具调用结束
    ToolCallEnd { id: String },
    /// 思考过程增量（extended thinking）
    ThinkingDelta { text: String },
    /// token 用量统计
    Usage {
        input_tokens: u64,
        output_tokens: u64,
    },
    /// 错误事件
    Error { message: String },
    /// 流结束
    Done,
}

/// 模型信息
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelInfo {
    /// 模型 ID（如 "claude-sonnet-4-6"）
    pub id: String,
    /// 人类可读名称（如 "Claude Sonnet 4.6"）
    pub name: String,
    /// 最大上下文窗口 token 数
    pub max_context_tokens: usize,
    /// 最大输出 token 数
    pub max_output_tokens: usize,
}

/// 聊天请求选项
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatOptions {
    /// 指定使用的模型 ID
    pub model: String,
    /// 最大输出 token 数
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    /// 采样温度 (0.0 - 2.0)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    /// 系统提示词
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_prompt: Option<String>,
    /// 可用工具定义列表
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<ToolDefinition>,
}

impl Default for ChatOptions {
    fn default() -> Self {
        Self {
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: Some(8192),
            temperature: None,
            system_prompt: None,
            tools: vec![],
        }
    }
}

// ──────────────────────────────────────────
// 工具相关类型（基本结构，spec 09 细化）
// ──────────────────────────────────────────

/// 工具定义（供 LLM 感知可调用工具）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolDefinition {
    /// 工具名称（唯一标识）
    pub name: String,
    /// 工具描述（供 LLM 理解用途）
    pub description: String,
    /// 参数 JSON Schema
    pub input_schema: serde_json::Value,
}

/// 工具执行结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolResult {
    /// 执行是否成功
    pub success: bool,
    /// 结果内容（文本形式，供 LLM 阅读）
    pub output: String,
    /// 可选的结构化数据
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

// ──────────────────────────────────────────
// 渲染相关类型
// ──────────────────────────────────────────

/// 文本样式
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextStyle {
    /// 前景色（ANSI 256 色码）
    pub fg: Option<u8>,
    /// 背景色（ANSI 256 色码）
    pub bg: Option<u8>,
    /// 是否加粗
    pub bold: bool,
    /// 是否斜体
    pub italic: bool,
    /// 是否有下划线
    pub underline: bool,
    /// 是否删除线
    pub strikethrough: bool,
}

/// 带样式的文本段
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyledSpan {
    /// 文本内容
    pub text: String,
    /// 样式
    pub style: TextStyle,
}

impl StyledSpan {
    /// 创建无样式的纯文本段
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            style: TextStyle::default(),
        }
    }

    /// 创建带样式的文本段
    pub fn styled(text: impl Into<String>, style: TextStyle) -> Self {
        Self {
            text: text.into(),
            style,
        }
    }
}

/// 渲染后的一行（由多个带样式的文本段组成）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedLine {
    /// 本行包含的文本段
    pub spans: Vec<StyledSpan>,
}

impl RenderedLine {
    /// 创建仅包含纯文本的行
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            spans: vec![StyledSpan::plain(text)],
        }
    }

    /// 从多个文本段创建行
    pub fn from_spans(spans: Vec<StyledSpan>) -> Self {
        Self { spans }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // PluginType 测试
    #[test]
    fn test_plugin_type_serialize() {
        assert_eq!(json!(PluginType::LlmProvider), "llm_provider");
        assert_eq!(json!(PluginType::Tool), "tool");
        assert_eq!(json!(PluginType::Renderer), "renderer");
        assert_eq!(json!(PluginType::Knowledge), "knowledge");
        assert_eq!(json!(PluginType::Extension), "extension");
    }

    #[test]
    fn test_plugin_type_deserialize() {
        assert_eq!(
            serde_json::from_str::<PluginType>(r#""llm_provider""#).unwrap(),
            PluginType::LlmProvider
        );
        assert_eq!(
            serde_json::from_str::<PluginType>(r#""tool""#).unwrap(),
            PluginType::Tool
        );
    }

    #[test]
    fn test_plugin_type_invalid_deserialize() {
        assert!(serde_json::from_str::<PluginType>(r#""unknown_type""#).is_err());
    }

    // PluginMetadata 测试
    #[test]
    fn test_plugin_metadata_roundtrip() {
        let meta = PluginMetadata {
            name: "test-plugin".to_string(),
            version: "0.1.0".to_string(),
            plugin_type: PluginType::LlmProvider,
            description: "Test plugin".to_string(),
            author: "Test Author".to_string(),
            dependencies: vec![],
        };
        let json = serde_json::to_string(&meta).unwrap();
        let deser: PluginMetadata = serde_json::from_str(&json).unwrap();
        assert_eq!(meta, deser);
    }

    #[test]
    fn test_plugin_metadata_with_dependencies() {
        let meta = PluginMetadata {
            name: "plugin-b".to_string(),
            version: "0.1.0".to_string(),
            plugin_type: PluginType::Tool,
            description: "B plugin".to_string(),
            author: "Author".to_string(),
            dependencies: vec!["plugin-a".to_string(), "plugin-c".to_string()],
        };
        assert_eq!(meta.dependencies.len(), 2);
        assert_eq!(meta.dependencies[0], "plugin-a");
    }

    // HealthStatus 测试
    #[test]
    fn test_health_status_variants() {
        match HealthStatus::Healthy {
            HealthStatus::Healthy => (),
            _ => panic!("Expected Healthy"),
        }
        match HealthStatus::Degraded("slow network".to_string()) {
            HealthStatus::Degraded(reason) => assert_eq!(reason, "slow network"),
            _ => panic!("Expected Degraded"),
        }
        match HealthStatus::Unhealthy("connection failed".to_string()) {
            HealthStatus::Unhealthy(reason) => assert_eq!(reason, "connection failed"),
            _ => panic!("Expected Unhealthy"),
        }
    }

    // Message 测试
    #[test]
    fn test_message_text_helper() {
        let msg = Message::text(Role::User, "Hello");
        assert_eq!(msg.role, Role::User);
        assert_eq!(msg.content.len(), 1);
        match &msg.content[0] {
            ContentBlock::Text { text } => assert_eq!(text, "Hello"),
            _ => panic!("Expected Text block"),
        }
    }

    #[test]
    fn test_message_roundtrip() {
        let msg = Message {
            role: Role::Assistant,
            content: vec![
                ContentBlock::Text {
                    text: "Hello".to_string(),
                },
                ContentBlock::ToolUse {
                    id: "tool-1".to_string(),
                    name: "read_file".to_string(),
                    input: json!({ "path": "/tmp/file.txt" }),
                },
            ],
        };
        let json = serde_json::to_string(&msg).unwrap();
        let deser: Message = serde_json::from_str(&json).unwrap();
        assert_eq!(msg, deser);
    }

    #[test]
    fn test_role_serialize() {
        assert_eq!(json!(Role::System), "system");
        assert_eq!(json!(Role::User), "user");
        assert_eq!(json!(Role::Assistant), "assistant");
        assert_eq!(json!(Role::Tool), "tool");
    }

    // StreamEvent 测试
    #[test]
    fn test_stream_event_text_delta() {
        let event = StreamEvent::TextDelta {
            text: "Hello".to_string(),
        };
        let json = serde_json::to_string(&event).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["type"], "text_delta");
        assert_eq!(parsed["text"], "Hello");
    }

    #[test]
    fn test_stream_event_tool_call_lifecycle() {
        let start = StreamEvent::ToolCallStart {
            id: "call-1".to_string(),
            name: "read_file".to_string(),
        };
        let delta = StreamEvent::ToolCallDelta {
            id: "call-1".to_string(),
            args_delta: r#"{"path":"/tmp""#.to_string(),
        };
        let end = StreamEvent::ToolCallEnd {
            id: "call-1".to_string(),
        };

        // 每个都能正常序列化
        let json = serde_json::to_string(&start).unwrap();
        assert!(json.contains(r#""type":"tool_call_start""#));
        assert!(serde_json::from_str::<StreamEvent>(&json).is_ok());

        let json = serde_json::to_string(&delta).unwrap();
        assert!(json.contains(r#""type":"tool_call_delta""#));

        let json = serde_json::to_string(&end).unwrap();
        assert!(json.contains(r#""type":"tool_call_end""#));
    }

    #[test]
    fn test_stream_event_done() {
        let event = StreamEvent::Done;
        let json = serde_json::to_string(&event).unwrap();
        assert_eq!(json, r#"{"type":"done"}"#);
    }

    #[test]
    fn test_stream_event_usage() {
        let event = StreamEvent::Usage {
            input_tokens: 100,
            output_tokens: 50,
        };
        let json = serde_json::to_string(&event).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["type"], "usage");
        assert_eq!(parsed["input_tokens"], 100);
        assert_eq!(parsed["output_tokens"], 50);
    }

    // ModelInfo 测试
    #[test]
    fn test_model_info_roundtrip() {
        let info = ModelInfo {
            id: "claude-sonnet-4-6".to_string(),
            name: "Claude Sonnet 4.6".to_string(),
            max_context_tokens: 200000,
            max_output_tokens: 8192,
        };
        let json = serde_json::to_string(&info).unwrap();
        let deser: ModelInfo = serde_json::from_str(&json).unwrap();
        assert_eq!(info, deser);
    }

    // ChatOptions 测试
    #[test]
    fn test_chat_options_default() {
        let opts = ChatOptions::default();
        assert_eq!(opts.model, "claude-sonnet-4-6");
        assert_eq!(opts.max_tokens, Some(8192));
        assert_eq!(opts.temperature, None);
        assert_eq!(opts.system_prompt, None);
        assert!(opts.tools.is_empty());
    }

    #[test]
    fn test_chat_options_roundtrip() {
        let opts = ChatOptions {
            model: "claude-opus-4-7".to_string(),
            max_tokens: Some(4096),
            temperature: Some(0.7),
            system_prompt: Some("You are helpful".to_string()),
            tools: vec![],
        };
        let json = serde_json::to_string(&opts).unwrap();
        let deser: ChatOptions = serde_json::from_str(&json).unwrap();
        assert_eq!(opts, deser);
    }

    #[test]
    fn test_chat_options_skip_none_serialization() {
        let opts = ChatOptions::default();
        let json = serde_json::to_string(&opts).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        // max_tokens 有值（Some(8192)），应该出现在 JSON 中
        assert!(parsed.get("max_tokens").is_some());
        // temperature 是 None，不应出现在 JSON 中
        assert!(parsed.get("temperature").is_none());
        // system_prompt 是 None，不应出现在 JSON 中
        assert!(parsed.get("system_prompt").is_none());
    }

    // ToolDefinition 测试
    #[test]
    fn test_tool_definition_roundtrip() {
        let tool = ToolDefinition {
            name: "read_file".to_string(),
            description: "Read a file".to_string(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" }
                },
                "required": ["path"]
            }),
        };
        let json = serde_json::to_string(&tool).unwrap();
        let deser: ToolDefinition = serde_json::from_str(&json).unwrap();
        assert_eq!(tool, deser);
    }

    // ToolResult 测试
    #[test]
    fn test_tool_result_success() {
        let result = ToolResult {
            success: true,
            output: "File content".to_string(),
            data: Some(json!({ "lines": 10 })),
        };
        let json = serde_json::to_string(&result).unwrap();
        let deser: ToolResult = serde_json::from_str(&json).unwrap();
        assert_eq!(result, deser);
    }

    #[test]
    fn test_tool_result_error() {
        let result = ToolResult {
            success: false,
            output: "File not found".to_string(),
            data: None,
        };
        let json = serde_json::to_string(&result).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["success"], false);
        assert_eq!(parsed["output"], "File not found");
        // data 是 None，不应出现在 JSON 中
        assert!(parsed.get("data").is_none());
    }

    // TextStyle 测试
    #[test]
    fn test_text_style_default() {
        let style = TextStyle::default();
        assert_eq!(style.fg, None);
        assert_eq!(style.bg, None);
        assert!(!style.bold);
        assert!(!style.italic);
        assert!(!style.underline);
        assert!(!style.strikethrough);
    }

    // StyledSpan 测试
    #[test]
    fn test_styled_span_plain() {
        let span = StyledSpan::plain("hello");
        assert_eq!(span.text, "hello");
        assert_eq!(span.style.fg, None);
    }

    #[test]
    fn test_styled_span_styled() {
        let style = TextStyle {
            fg: Some(255),
            bold: true,
            ..Default::default()
        };
        let span = StyledSpan::styled("hello", style.clone());
        assert_eq!(span.text, "hello");
        assert_eq!(span.style.fg, Some(255));
        assert!(span.style.bold);
    }

    // RenderedLine 测试
    #[test]
    fn test_rendered_line_plain() {
        let line = RenderedLine::plain("hello world");
        assert_eq!(line.spans.len(), 1);
        assert_eq!(line.spans[0].text, "hello world");
    }

    #[test]
    fn test_rendered_line_from_spans() {
        let style1 = TextStyle {
            fg: Some(255),
            ..Default::default()
        };
        let style2 = TextStyle {
            fg: Some(100),
            bold: true,
            ..Default::default()
        };
        let line = RenderedLine::from_spans(vec![
            StyledSpan::styled("hello ", style1),
            StyledSpan::styled("world", style2),
        ]);
        assert_eq!(line.spans.len(), 2);
        assert_eq!(line.spans[0].text, "hello ");
        assert_eq!(line.spans[1].text, "world");
    }

    // ContentBlock 测试
    #[test]
    fn test_content_block_text_roundtrip() {
        let block = ContentBlock::Text {
            text: "Hello".to_string(),
        };
        let json = serde_json::to_string(&block).unwrap();
        assert!(json.contains(r#""type":"text""#));
        let deser: ContentBlock = serde_json::from_str(&json).unwrap();
        assert_eq!(block, deser);
    }

    #[test]
    fn test_content_block_tool_use_roundtrip() {
        let block = ContentBlock::ToolUse {
            id: "tool-1".to_string(),
            name: "read_file".to_string(),
            input: json!({ "path": "/tmp/file.txt" }),
        };
        let json = serde_json::to_string(&block).unwrap();
        assert!(json.contains(r#""type":"tool_use""#));
        let deser: ContentBlock = serde_json::from_str(&json).unwrap();
        assert_eq!(block, deser);
    }

    #[test]
    fn test_content_block_tool_result_roundtrip() {
        let block = ContentBlock::ToolResult {
            tool_use_id: "tool-1".to_string(),
            content: "Success".to_string(),
            is_error: false,
        };
        let json = serde_json::to_string(&block).unwrap();
        assert!(json.contains(r#""type":"tool_result""#));
        let deser: ContentBlock = serde_json::from_str(&json).unwrap();
        assert_eq!(block, deser);
    }
}

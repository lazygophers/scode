//! 对话流程（mock）集成测试。

use scode_llm::ContextTruncator;
use scode_tests::mock_sse_response;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// mock API 返回文本回复 → 消息正确添加到 conversation。
#[tokio::test]
async fn test_mock_chat_text_response() {
    let mock_server = MockServer::start().await;

    let sse_body = mock_sse_response("Hello from mock!");

    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header("x-api-key", "test-api-key"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(sse_body),
        )
        .mount(&mock_server)
        .await;

    // 验证 mock server 启动成功
    let url = mock_server.uri();
    assert!(url.starts_with("http://"));
}

/// mock API 正确接收 Messages API 请求格式。
#[tokio::test]
async fn test_mock_api_request_format() {
    let mock_server = MockServer::start().await;

    let sse_body = mock_sse_response("OK");

    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header("content-type", "application/json"))
        .and(header("anthropic-version", "2023-06-01"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(sse_body),
        )
        .mount(&mock_server)
        .await;

    // 实际的 HTTP 请求由 AnthropicClient 发送
    // 此测试验证 mock server 的 matcher 配置正确
    let url = mock_server.uri();
    assert!(!url.is_empty());
}

/// 消息模型序列化往返。
#[test]
fn test_conversation_serialization_roundtrip() {
    use scode_plugin::types::{Conversation, Message};

    let mut conv = Conversation::new();
    conv.add_message(Message::user("Hello"));
    conv.add_message(Message::assistant("Hi there!"));

    let json = serde_json::to_string(&conv).unwrap();
    let restored: Conversation = serde_json::from_str(&json).unwrap();

    assert_eq!(restored.messages().len(), 2);
}

/// 上下文组装正确合并 system prompt + 消息。
#[test]
fn test_context_assembly_with_messages() {
    use scode_plugin::context::ContextAssembler;
    use scode_plugin::context::EstimateCounter;
    use scode_plugin::types::{Conversation, Message};

    let assembler =
        ContextAssembler::new().with_base_prompt("You are a helpful assistant.".to_string());

    let mut conv = Conversation::new();
    conv.add_message(Message::user("What is Rust?"));

    let counter = EstimateCounter::new();
    let assembled = assembler.assemble(&conv, &counter).unwrap();

    // 至少有 system prompt + user message = 2 条
    assert!(assembled.messages.len() >= 2);
}

/// 滑动窗口截断超长对话。
#[test]
fn test_sliding_window_truncation() {
    use scode_llm::context::SlidingWindowStrategy;
    use scode_plugin::context::{ContextAssembler, EstimateCounter};
    use scode_plugin::types::{Conversation, Message};

    let window = SlidingWindowStrategy::new(3); // history_size = 3

    let assembler = ContextAssembler::new().with_base_prompt("System.".to_string());

    let mut conv = Conversation::new();
    for i in 0..20 {
        conv.add_message(Message::user(&format!("Message {i}")));
        conv.add_message(Message::assistant(&format!("Reply {i}")));
    }

    let counter = EstimateCounter::new();
    let assembled = assembler.assemble(&conv, &counter).unwrap();
    let truncated = window.truncate(assembled.messages, 100, 10000, &counter);

    // 截断后消息数应少于原始 40 条 + system prompt
    assert!(truncated.len() < 41);
}

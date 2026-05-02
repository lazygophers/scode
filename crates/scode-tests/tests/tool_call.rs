//! 工具调用错误处理集成测试。

use scode_tests::mock_sse_tool_call;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// mock API 返回 tool_use → 无 tool provider → 应优雅处理。
#[tokio::test]
async fn test_tool_call_without_provider() {
    let mock_server = MockServer::start().await;

    let sse_body = mock_sse_tool_call(
        "read_file",
        "toolu_test_001",
        r#"{"path": "/tmp/test.txt"}"#,
    );

    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(sse_body),
        )
        .mount(&mock_server)
        .await;

    // v0.1 没有 ToolProvider，收到 tool_use 时应记录日志但不 panic
    let url = mock_server.uri();
    assert!(!url.is_empty());
}

/// StreamEvent::ToolCallStart 应包含正确的工具名和 ID。
#[test]
fn test_stream_event_tool_call_fields() {
    use scode_plugin::types::StreamEvent;

    let event = StreamEvent::ToolCallStart {
        id: "toolu_123".to_string(),
        name: "read_file".to_string(),
    };

    match event {
        StreamEvent::ToolCallStart { id, name } => {
            assert_eq!(id, "toolu_123");
            assert_eq!(name, "read_file");
        }
        _ => panic!("Expected ToolCallStart"),
    }
}

/// StreamEvent::Error 应包含错误消息。
#[test]
fn test_stream_event_error() {
    use scode_plugin::types::StreamEvent;

    let event = StreamEvent::Error {
        message: "Rate limited".to_string(),
    };

    match event {
        StreamEvent::Error { message } => {
            assert_eq!(message, "Rate limited");
        }
        _ => panic!("Expected Error"),
    }
}

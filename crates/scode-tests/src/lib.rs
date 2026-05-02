//! 集成测试共用辅助函数。

use std::fs;
use std::path::{Path, PathBuf};

/// 创建临时配置文件，返回文件路径。
///
/// # Arguments
/// * `dir` - 临时目录路径
/// * `content` - YAML 配置内容
///
/// # Returns
/// 配置文件的完整路径
pub fn write_temp_config(dir: &Path, content: &str) -> PathBuf {
    let config_path = dir.join("config.yaml");
    fs::write(&config_path, content).expect("Failed to write temp config");
    config_path
}

/// 创建临时 agent.md 文件。
///
/// # Arguments
/// * `dir` - 项目目录路径
/// * `content` - agent.md 内容
///
/// # Returns
/// agent.md 文件的完整路径
pub fn write_temp_agent_md(dir: &Path, content: &str) -> PathBuf {
    let agent_path = dir.join("agent.md");
    fs::write(&agent_path, content).expect("Failed to write temp agent.md");
    agent_path
}

/// 构造 mock Anthropic SSE 响应体。
///
/// 生成一个最小的 SSE 流，包含一条文本回复。
///
/// # Arguments
/// * `text` - 回复文本内容
///
/// # Returns
/// SSE 格式的响应体字符串
pub fn mock_sse_response(text: &str) -> String {
    // Anthropic Messages API SSE 格式
    let message_start = serde_json::json!({
        "type": "message_start",
        "message": {
            "id": "msg_test_001",
            "type": "message",
            "role": "assistant",
            "content": [],
            "model": "claude-sonnet-4-6",
            "usage": { "input_tokens": 10, "output_tokens": 0 }
        }
    });

    let content_start = serde_json::json!({
        "type": "content_block_start",
        "index": 0,
        "content_block": { "type": "text", "text": "" }
    });

    let content_delta = serde_json::json!({
        "type": "content_block_delta",
        "index": 0,
        "delta": { "type": "text_delta", "text": text }
    });

    let content_stop = serde_json::json!({
        "type": "content_block_stop",
        "index": 0
    });

    let message_delta = serde_json::json!({
        "type": "message_delta",
        "delta": { "stop_reason": "end_turn" },
        "usage": { "output_tokens": 5 }
    });

    let message_stop = serde_json::json!({
        "type": "message_stop"
    });

    format!(
        "event: message_start\ndata: {}\n\n\
         event: content_block_start\ndata: {}\n\n\
         event: content_block_delta\ndata: {}\n\n\
         event: content_block_stop\ndata: {}\n\n\
         event: message_delta\ndata: {}\n\n\
         event: message_stop\ndata: {}\n\n",
        message_start, content_start, content_delta, content_stop, message_delta, message_stop,
    )
}

/// 构造 mock Anthropic SSE 响应体：服务端错误 (500)。
pub fn mock_sse_error_500() -> String {
    // 500 不返回 SSE，返回 JSON 错误体
    serde_json::json!({
        "type": "error",
        "error": {
            "type": "api_error",
            "message": "Internal server error"
        }
    })
    .to_string()
}

/// 构造 mock Anthropic SSE 响应体：包含 tool_use。
///
/// # Arguments
/// * `tool_name` - 工具名称
/// * `tool_id` - 工具调用 ID
/// * `input_json` - 工具输入 JSON
pub fn mock_sse_tool_call(tool_name: &str, tool_id: &str, input_json: &str) -> String {
    let message_start = serde_json::json!({
        "type": "message_start",
        "message": {
            "id": "msg_test_tool",
            "type": "message",
            "role": "assistant",
            "content": [],
            "model": "claude-sonnet-4-6",
            "usage": { "input_tokens": 15, "output_tokens": 0 }
        }
    });

    let content_start = serde_json::json!({
        "type": "content_block_start",
        "index": 0,
        "content_block": {
            "type": "tool_use",
            "id": tool_id,
            "name": tool_name,
            "input": {}
        }
    });

    let content_delta = serde_json::json!({
        "type": "content_block_delta",
        "index": 0,
        "delta": {
            "type": "input_json_delta",
            "partial_json": input_json
        }
    });

    let content_stop = serde_json::json!({
        "type": "content_block_stop",
        "index": 0
    });

    let message_delta = serde_json::json!({
        "type": "message_delta",
        "delta": { "stop_reason": "tool_use" },
        "usage": { "output_tokens": 10 }
    });

    let message_stop = serde_json::json!({
        "type": "message_stop"
    });

    format!(
        "event: message_start\ndata: {}\n\n\
         event: content_block_start\ndata: {}\n\n\
         event: content_block_delta\ndata: {}\n\n\
         event: content_block_stop\ndata: {}\n\n\
         event: message_delta\ndata: {}\n\n\
         event: message_stop\ndata: {}\n\n",
        message_start, content_start, content_delta, content_stop, message_delta, message_stop,
    )
}

/// 最小可用配置 YAML（使用 mock server URL）。
///
/// # Arguments
/// * `base_url` - mock server 的 base URL
pub fn minimal_config_yaml(base_url: &str) -> String {
    format!(
        r#"general:
  default_model: claude-sonnet-4-6
  theme: dark
  language: zh-CN
  log_level: info

providers:
  anthropic:
    api_key: "test-api-key-for-mock"
    base_url: "{base_url}"
    models:
      - claude-sonnet-4-6

context:
  max_tokens: 200000
  strategy: sliding_window
  history_size: 50

retry:
  max_attempts: 3
  initial_delay_ms: 100
  max_delay_ms: 1000
  backoff_multiplier: 2.0

plugins:
  enabled:
    - provider-anthropic
  disabled: []
"#
    )
}

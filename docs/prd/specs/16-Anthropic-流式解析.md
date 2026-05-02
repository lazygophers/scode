# 16-Anthropic-流式解析

## 元信息
- 依赖: [01-项目脚手架, 02-错误与日志, 06-插件trait, 15-Anthropic-HTTP客户端]
- 产出:
  - `crates/scode-provider-anthropic/src/sse.rs`（新建）
  - `crates/scode-provider-anthropic/src/lib.rs`（修改，导出 sse 模块）
- 预计代码行数: ~520
- 验收命令: `cargo test -p scode-provider-anthropic`

## 目标
解析 Anthropic Messages API 的 SSE (Server-Sent Events) 流式响应，将原始字节流逐行解析为 scode 的 `StreamEvent` 枚举。支持文本增量、工具调用（含 JSON 片段累积）、思考过程增量和 token 用量统计。

## 约束
- MUST: 使用 `reqwest::Response::bytes_stream()` 获取原始字节流，手动逐行解析 SSE
- MUST: 不引入第三方 SSE crate（如 `eventsource-stream`、`reqwest-eventsource`）
- MUST: 工具参数 JSON 片段（`input_json_delta`）在 `content_block_delta` 期间累积到 `tool_args_buffer`，在 `content_block_stop` 时不再累积（完整 JSON 可由调用方拼接所有 `ToolCallDelta.args_delta`）
- MUST: SSE 注释行（以 `:` 开头）被忽略
- MUST: 空行标记事件边界
- MUST: `parse_stream` 返回 `Pin<Box<dyn Stream<Item = Result<StreamEvent>> + Send>>`
- MUST: 解析错误产生 `StreamEvent::Error`，不中断流
- MUST NOT: 不修改 spec 15 的 `client.rs` 和 `types.rs`
- MUST NOT: 不引入本 spec 未列出的外部依赖
- 只修改以下文件: `crates/scode-provider-anthropic/src/sse.rs`, `crates/scode-provider-anthropic/src/lib.rs`

## 前置知识

06-插件trait 产出了 `StreamEvent`：

```rust
// crates/scode-plugin/src/types.rs

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StreamEvent {
    TextDelta { text: String },
    ToolCallStart { id: String, name: String },
    ToolCallDelta { id: String, args_delta: String },
    ToolCallEnd { id: String },
    ThinkingDelta { text: String },
    Usage { input_tokens: u64, output_tokens: u64 },
    Error { message: String },
    Done,
}
```

15-Anthropic-HTTP客户端 产出了 `AnthropicClient::send_stream()`，返回 `reqwest::Response`。

### Anthropic SSE 协议

每个 SSE 事件由 `event:` 行和 `data:` 行组成，事件间以空行分隔：

```
event: message_start
data: {"type":"message_start","message":{...}}

event: content_block_start
data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}

event: content_block_delta
data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hello"}}

event: content_block_stop
data: {"type":"content_block_stop","index":0}

event: message_delta
data: {"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":15}}

event: message_stop
data: {"type":"message_stop"}
```

工具调用事件：

```
event: content_block_start
data: {"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_xxx","name":"get_weather","input":{}}}

event: content_block_delta
data: {"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"location\":"}}

event: content_block_delta
data: {"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"\"Tokyo\"}"}}

event: content_block_stop
data: {"type":"content_block_stop","index":1}
```

思考事件：

```
event: content_block_start
data: {"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}

event: content_block_delta
data: {"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"Let me think..."}}

event: content_block_stop
data: {"type":"content_block_stop","index":0}
```

### SSE → StreamEvent 映射表

| SSE 事件 | StreamEvent |
|----------|-------------|
| `content_block_delta` + `text_delta` | `TextDelta { text }` |
| `content_block_start` + `tool_use` | `ToolCallStart { id, name }` |
| `content_block_delta` + `input_json_delta` | `ToolCallDelta { id, args_delta }` |
| `content_block_stop`（当前块是 tool_use） | `ToolCallEnd { id }` |
| `content_block_delta` + `thinking_delta` | `ThinkingDelta { text }` |
| `message_delta`（含 usage） | `Usage { input_tokens, output_tokens }` |
| `message_stop` | `Done` |
| `message_start`（含 usage） | `Usage { input_tokens, output_tokens }` |
| JSON 解析错误 | `Error { message }` |

## 文件清单

| 文件路径 | 操作 | 说明 |
|---------|------|------|
| `crates/scode-provider-anthropic/src/sse.rs` | 新建 | SseParser 实现：SSE 行解析 + 字节流转 StreamEvent |
| `crates/scode-provider-anthropic/src/lib.rs` | 修改 | 添加 `pub mod sse;` 导出 |

## 数据结构

```rust
// crates/scode-provider-anthropic/src/sse.rs

/// SSE 解析器
///
/// 维护当前内容块的状态，将 SSE 行逐步解析为 `StreamEvent`。
/// 工具调用时累积 JSON 片段到 `tool_args_buffer`。
pub struct SseParser {
    /// 当前事件类型（由 `event:` 行设置，`data:` 行消费后清空）
    current_event: Option<String>,

    /// 当前内容块类型: "text" | "tool_use" | "thinking"
    current_block_type: Option<String>,

    /// 当前工具调用 ID（content_block_start 时设置）
    current_block_id: Option<String>,

    /// 当前工具名称（content_block_start 时设置）
    current_block_name: Option<String>,

    /// 工具参数 JSON 片段累积缓冲区
    tool_args_buffer: String,
}
```

## 函数签名

```rust
impl SseParser {
    /// 创建新的 SSE 解析器
    pub fn new() -> Self;

    /// 解析单行 SSE 文本，返回可能产生的 StreamEvent
    ///
    /// # SSE 行格式
    /// - `event: xxx` → 记录事件类型，返回 None
    /// - `data: {...}` → 解析 JSON，结合当前事件类型产生 StreamEvent
    /// - `data: [DONE]` → 返回 None（实际结束由 message_stop 处理）
    /// - `: comment` → 忽略，返回 None
    /// - 空行 → 事件边界，返回 None
    /// - 其他 → 忽略，返回 None
    pub fn parse_line(&mut self, line: &str) -> Option<StreamEvent>;

    /// 将 reqwest::Response 的字节流转换为 StreamEvent 流
    ///
    /// 内部处理:
    /// 1. `bytes_stream()` 获取 `Stream<Item = Result<Bytes>>`
    /// 2. 字节累积到行缓冲区，按 `\n` 分割
    /// 3. 每行调用 `parse_line()`，过滤 None
    /// 4. 返回 `Pin<Box<dyn Stream<Item = Result<StreamEvent>> + Send>>`
    pub fn parse_stream(
        response: reqwest::Response,
    ) -> std::pin::Pin<
        Box<dyn futures_core::Stream<Item = scode_core::Result<StreamEvent>> + Send>,
    >;
}
```

## 实现步骤

### 步骤 1: 新建 `crates/scode-provider-anthropic/src/sse.rs`

- 文件: `crates/scode-provider-anthropic/src/sse.rs`
- 操作: 新建
- 内容:

```rust
//! Anthropic SSE (Server-Sent Events) 流式响应解析器
//!
//! 将 Anthropic Messages API 的 SSE 字节流逐行解析，
//! 转换为 scode 的 `StreamEvent` 枚举。
//!
//! # SSE 协议
//! - `event: <type>` 行设置事件类型
//! - `data: <json>` 行包含事件数据
//! - 空行是事件边界
//! - `: <comment>` 行被忽略

use std::pin::Pin;

use futures_core::Stream;
use tokio_stream::StreamExt;
use tracing::{trace, warn};

use scode_core::error::{Result, ScodeError};
use scode_plugin::types::StreamEvent;

// ──────────────────────────────────────────
// SseParser
// ──────────────────────────────────────────

/// SSE 解析器
///
/// 有状态解析器，跟踪当前内容块信息以正确映射 SSE 事件到 StreamEvent。
///
/// # 状态管理
/// - `current_event`: 由 `event:` 行设置，在处理 `data:` 行后被清空
/// - `current_block_type`: 由 `content_block_start` 设置，由 `content_block_stop` 清空
/// - `current_block_id`/`current_block_name`: 工具调用块的 ID 和名称
/// - `tool_args_buffer`: 累积工具参数 JSON 片段
pub struct SseParser {
    /// 当前事件类型（由 `event:` 行设置）
    current_event: Option<String>,

    /// 当前内容块类型: "text" | "tool_use" | "thinking"
    current_block_type: Option<String>,

    /// 当前工具调用 ID
    current_block_id: Option<String>,

    /// 当前工具名称
    current_block_name: Option<String>,

    /// 工具参数 JSON 片段累积缓冲区
    tool_args_buffer: String,
}

impl SseParser {
    /// 创建新的 SSE 解析器
    pub fn new() -> Self {
        Self {
            current_event: None,
            current_block_type: None,
            current_block_id: None,
            current_block_name: None,
            tool_args_buffer: String::new(),
        }
    }

    /// 解析单行 SSE 文本
    ///
    /// # 返回
    /// - `Some(StreamEvent)`: 该行产生了一个有效事件
    /// - `None`: 该行不产生事件（event 行、注释行、空行等）
    pub fn parse_line(&mut self, line: &str) -> Option<StreamEvent> {
        let line = line.trim_end_matches('\r');

        // 空行: 事件边界，重置 current_event
        if line.is_empty() {
            self.current_event = None;
            return None;
        }

        // 注释行: 以 ':' 开头
        if line.starts_with(':') {
            return None;
        }

        // event 行: 记录事件类型
        if let Some(event_type) = line.strip_prefix("event: ") {
            self.current_event = Some(event_type.to_string());
            return None;
        }

        // data 行: 解析 JSON
        if let Some(data) = line.strip_prefix("data: ") {
            // data: [DONE] 是某些实现的流结束标记
            if data == "[DONE]" {
                return Some(StreamEvent::Done);
            }

            return self.parse_data(data);
        }

        // 其他行: 忽略
        None
    }

    /// 解析 data 行的 JSON 内容
    fn parse_data(&mut self, data: &str) -> Option<StreamEvent> {
        let json: serde_json::Value = match serde_json::from_str(data) {
            Ok(v) => v,
            Err(e) => {
                warn!(data = %data, error = %e, "failed to parse SSE data as JSON");
                return Some(StreamEvent::Error {
                    message: format!("SSE JSON parse error: {e}"),
                });
            }
        };

        let event_type = json["type"].as_str().unwrap_or("");

        match event_type {
            "message_start" => self.handle_message_start(&json),
            "content_block_start" => self.handle_content_block_start(&json),
            "content_block_delta" => self.handle_content_block_delta(&json),
            "content_block_stop" => self.handle_content_block_stop(&json),
            "message_delta" => self.handle_message_delta(&json),
            "message_stop" => Some(StreamEvent::Done),
            "ping" => None,
            other => {
                trace!(event_type = %other, "ignoring unknown SSE event type");
                None
            }
        }
    }

    /// 处理 message_start 事件
    ///
    /// 提取 input_tokens 作为 Usage 事件（output_tokens 在 message_delta 中报告）。
    fn handle_message_start(&self, json: &serde_json::Value) -> Option<StreamEvent> {
        let usage = &json["message"]["usage"];
        let input_tokens = usage["input_tokens"].as_u64().unwrap_or(0);
        let output_tokens = usage["output_tokens"].as_u64().unwrap_or(0);

        if input_tokens > 0 || output_tokens > 0 {
            Some(StreamEvent::Usage {
                input_tokens,
                output_tokens,
            })
        } else {
            None
        }
    }

    /// 处理 content_block_start 事件
    ///
    /// 根据 content_block.type 设置解析器状态:
    /// - "text": 记录块类型，不产生事件
    /// - "tool_use": 记录块类型、ID、名称，产生 ToolCallStart
    /// - "thinking": 记录块类型，不产生事件
    fn handle_content_block_start(&mut self, json: &serde_json::Value) -> Option<StreamEvent> {
        let block = &json["content_block"];
        let block_type = block["type"].as_str().unwrap_or("").to_string();

        self.current_block_type = Some(block_type.clone());

        match block_type.as_str() {
            "text" => None,
            "tool_use" => {
                let id = block["id"].as_str().unwrap_or("").to_string();
                let name = block["name"].as_str().unwrap_or("").to_string();
                self.current_block_id = Some(id.clone());
                self.current_block_name = Some(name.clone());
                self.tool_args_buffer.clear();

                Some(StreamEvent::ToolCallStart { id, name })
            }
            "thinking" => None,
            other => {
                trace!(block_type = %other, "ignoring unknown content block type");
                None
            }
        }
    }

    /// 处理 content_block_delta 事件
    ///
    /// 根据 delta.type 产生对应的 StreamEvent:
    /// - "text_delta": TextDelta
    /// - "input_json_delta": ToolCallDelta（同时累积到 buffer）
    /// - "thinking_delta": ThinkingDelta
    fn handle_content_block_delta(&mut self, json: &serde_json::Value) -> Option<StreamEvent> {
        let delta = &json["delta"];
        let delta_type = delta["type"].as_str().unwrap_or("");

        match delta_type {
            "text_delta" => {
                let text = delta["text"].as_str().unwrap_or("").to_string();
                Some(StreamEvent::TextDelta { text })
            }
            "input_json_delta" => {
                let partial_json = delta["partial_json"].as_str().unwrap_or("").to_string();
                self.tool_args_buffer.push_str(&partial_json);

                let id = self.current_block_id.clone().unwrap_or_default();
                Some(StreamEvent::ToolCallDelta {
                    id,
                    args_delta: partial_json,
                })
            }
            "thinking_delta" => {
                let thinking = delta["thinking"].as_str().unwrap_or("").to_string();
                Some(StreamEvent::ThinkingDelta { text: thinking })
            }
            other => {
                trace!(delta_type = %other, "ignoring unknown delta type");
                None
            }
        }
    }

    /// 处理 content_block_stop 事件
    ///
    /// 如果当前块是 tool_use，产生 ToolCallEnd 并清理状态。
    fn handle_content_block_stop(&mut self, _json: &serde_json::Value) -> Option<StreamEvent> {
        let event = match self.current_block_type.as_deref() {
            Some("tool_use") => {
                let id = self.current_block_id.clone().unwrap_or_default();
                Some(StreamEvent::ToolCallEnd { id })
            }
            _ => None,
        };

        // 清理当前块状态
        self.current_block_type = None;
        self.current_block_id = None;
        self.current_block_name = None;
        self.tool_args_buffer.clear();

        event
    }

    /// 处理 message_delta 事件
    ///
    /// 提取 output_tokens 作为 Usage 事件。
    fn handle_message_delta(&self, json: &serde_json::Value) -> Option<StreamEvent> {
        let usage = &json["usage"];
        if usage.is_object() {
            let output_tokens = usage["output_tokens"].as_u64().unwrap_or(0);
            // message_delta 的 usage 通常只有 output_tokens
            Some(StreamEvent::Usage {
                input_tokens: 0,
                output_tokens,
            })
        } else {
            None
        }
    }

    /// 将 reqwest::Response 的字节流转换为 StreamEvent 流
    ///
    /// # 实现细节
    /// 1. 调用 `response.bytes_stream()` 获取 `Stream<Item = Result<Bytes>>`
    /// 2. 维护行缓冲区，收到的字节追加到缓冲区
    /// 3. 按 `\n` 分割为完整行，每行调用 `parse_line()`
    /// 4. 过滤 `None`，将 `Some(event)` 包装为 `Ok(event)` 输出
    /// 5. 字节流错误转换为 `Err(ScodeError::NetworkError)`
    pub fn parse_stream(
        response: reqwest::Response,
    ) -> Pin<Box<dyn Stream<Item = Result<StreamEvent>> + Send>> {
        let byte_stream = response.bytes_stream();

        let stream = async_stream::stream! {
            let mut parser = SseParser::new();
            let mut line_buffer = String::new();

            tokio::pin!(byte_stream);

            while let Some(chunk_result) = byte_stream.next().await {
                let chunk = match chunk_result {
                    Ok(bytes) => bytes,
                    Err(e) => {
                        yield Err(ScodeError::NetworkError {
                            message: format!("SSE byte stream error: {e}"),
                            source: Some(Box::new(e)),
                        });
                        return;
                    }
                };

                // 将字节追加到行缓冲区
                let text = match std::str::from_utf8(&chunk) {
                    Ok(s) => s,
                    Err(e) => {
                        yield Ok(StreamEvent::Error {
                            message: format!("SSE UTF-8 decode error: {e}"),
                        });
                        continue;
                    }
                };
                line_buffer.push_str(text);

                // 按换行符分割，处理完整行
                while let Some(newline_pos) = line_buffer.find('\n') {
                    let line = line_buffer[..newline_pos].to_string();
                    line_buffer = line_buffer[newline_pos + 1..].to_string();

                    if let Some(event) = parser.parse_line(&line) {
                        yield Ok(event);
                    }
                }
            }

            // 处理缓冲区中剩余的不完整行（如果有）
            if !line_buffer.is_empty() {
                if let Some(event) = parser.parse_line(&line_buffer) {
                    yield Ok(event);
                }
            }
        };

        Box::pin(stream)
    }
}

impl Default for SseParser {
    fn default() -> Self {
        Self::new()
    }
}

// ──────────────────────────────────────────
// 测试
// ──────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    // ── 辅助函数 ──

    /// 将多行 SSE 文本输入解析器，收集产生的所有 StreamEvent
    fn parse_sse_lines(lines: &[&str]) -> Vec<StreamEvent> {
        let mut parser = SseParser::new();
        lines
            .iter()
            .filter_map(|line| parser.parse_line(line))
            .collect()
    }

    // ── 测试: 文本增量 ──

    #[test]
    fn test_text_delta() {
        let events = parse_sse_lines(&[
            "event: content_block_start",
            r#"data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
            "",
            "event: content_block_delta",
            r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hello"}}"#,
            "",
            "event: content_block_delta",
            r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":" world"}}"#,
            "",
        ]);

        assert_eq!(events.len(), 2);
        assert_eq!(
            events[0],
            StreamEvent::TextDelta {
                text: "Hello".to_string()
            }
        );
        assert_eq!(
            events[1],
            StreamEvent::TextDelta {
                text: " world".to_string()
            }
        );
    }

    // ── 测试: 工具调用完整流程 ──

    #[test]
    fn test_tool_call_full_sequence() {
        let events = parse_sse_lines(&[
            "event: content_block_start",
            r#"data: {"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_abc","name":"get_weather","input":{}}}"#,
            "",
            "event: content_block_delta",
            r#"data: {"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"location\":"}}"#,
            "",
            "event: content_block_delta",
            r#"data: {"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"\"Tokyo\"}"}}"#,
            "",
            "event: content_block_stop",
            r#"data: {"type":"content_block_stop","index":1}"#,
            "",
        ]);

        assert_eq!(events.len(), 4);

        // ToolCallStart
        assert_eq!(
            events[0],
            StreamEvent::ToolCallStart {
                id: "toolu_abc".to_string(),
                name: "get_weather".to_string(),
            }
        );

        // ToolCallDelta 1
        assert_eq!(
            events[1],
            StreamEvent::ToolCallDelta {
                id: "toolu_abc".to_string(),
                args_delta: "{\"location\":".to_string(),
            }
        );

        // ToolCallDelta 2
        assert_eq!(
            events[2],
            StreamEvent::ToolCallDelta {
                id: "toolu_abc".to_string(),
                args_delta: "\"Tokyo\"}".to_string(),
            }
        );

        // ToolCallEnd
        assert_eq!(
            events[3],
            StreamEvent::ToolCallEnd {
                id: "toolu_abc".to_string(),
            }
        );
    }

    // ── 测试: 思考增量 ──

    #[test]
    fn test_thinking_delta() {
        let events = parse_sse_lines(&[
            "event: content_block_start",
            r#"data: {"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}"#,
            "",
            "event: content_block_delta",
            r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"Let me think..."}}"#,
            "",
            "event: content_block_stop",
            r#"data: {"type":"content_block_stop","index":0}"#,
            "",
        ]);

        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0],
            StreamEvent::ThinkingDelta {
                text: "Let me think...".to_string()
            }
        );
    }

    // ── 测试: message_start 的 Usage ──

    #[test]
    fn test_message_start_usage() {
        let events = parse_sse_lines(&[
            "event: message_start",
            r#"data: {"type":"message_start","message":{"id":"msg_xxx","type":"message","role":"assistant","content":[],"model":"claude-sonnet-4-6","usage":{"input_tokens":25,"output_tokens":1}}}"#,
            "",
        ]);

        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0],
            StreamEvent::Usage {
                input_tokens: 25,
                output_tokens: 1,
            }
        );
    }

    // ── 测试: message_delta 的 Usage ──

    #[test]
    fn test_message_delta_usage() {
        let events = parse_sse_lines(&[
            "event: message_delta",
            r#"data: {"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":42}}"#,
            "",
        ]);

        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0],
            StreamEvent::Usage {
                input_tokens: 0,
                output_tokens: 42,
            }
        );
    }

    // ── 测试: message_stop → Done ──

    #[test]
    fn test_message_stop() {
        let events = parse_sse_lines(&[
            "event: message_stop",
            r#"data: {"type":"message_stop"}"#,
            "",
        ]);

        assert_eq!(events.len(), 1);
        assert_eq!(events[0], StreamEvent::Done);
    }

    // ── 测试: data: [DONE] ──

    #[test]
    fn test_data_done_marker() {
        let events = parse_sse_lines(&["data: [DONE]"]);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0], StreamEvent::Done);
    }

    // ── 测试: 注释行被忽略 ──

    #[test]
    fn test_comment_lines_ignored() {
        let events = parse_sse_lines(&[
            ": this is a comment",
            ":another comment",
        ]);
        assert_eq!(events.len(), 0);
    }

    // ── 测试: 空行不产生事件 ──

    #[test]
    fn test_empty_lines() {
        let events = parse_sse_lines(&["", "", ""]);
        assert_eq!(events.len(), 0);
    }

    // ── 测试: JSON 解析错误产生 Error 事件 ──

    #[test]
    fn test_invalid_json_produces_error() {
        let events = parse_sse_lines(&["data: {invalid json}"]);
        assert_eq!(events.len(), 1);
        match &events[0] {
            StreamEvent::Error { message } => {
                assert!(message.contains("SSE JSON parse error"));
            }
            other => panic!("expected Error, got {:?}", other),
        }
    }

    // ── 测试: 未知事件类型被忽略 ──

    #[test]
    fn test_unknown_event_type_ignored() {
        let events = parse_sse_lines(&[
            "event: ping",
            r#"data: {"type":"ping"}"#,
            "",
        ]);
        assert_eq!(events.len(), 0);
    }

    // ── 测试: 完整对话流 ──

    #[test]
    fn test_full_conversation_stream() {
        let events = parse_sse_lines(&[
            // message_start
            "event: message_start",
            r#"data: {"type":"message_start","message":{"id":"msg_001","type":"message","role":"assistant","content":[],"model":"claude-sonnet-4-6","usage":{"input_tokens":10,"output_tokens":1}}}"#,
            "",
            // text block start
            "event: content_block_start",
            r#"data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
            "",
            // text deltas
            "event: content_block_delta",
            r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hello"}}"#,
            "",
            "event: content_block_delta",
            r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"!"}}"#,
            "",
            // text block end
            "event: content_block_stop",
            r#"data: {"type":"content_block_stop","index":0}"#,
            "",
            // message_delta with usage
            "event: message_delta",
            r#"data: {"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":5}}"#,
            "",
            // message_stop
            "event: message_stop",
            r#"data: {"type":"message_stop"}"#,
            "",
        ]);

        assert_eq!(events.len(), 5);
        assert_eq!(
            events[0],
            StreamEvent::Usage {
                input_tokens: 10,
                output_tokens: 1,
            }
        );
        assert_eq!(
            events[1],
            StreamEvent::TextDelta {
                text: "Hello".to_string()
            }
        );
        assert_eq!(
            events[2],
            StreamEvent::TextDelta {
                text: "!".to_string()
            }
        );
        assert_eq!(
            events[3],
            StreamEvent::Usage {
                input_tokens: 0,
                output_tokens: 5,
            }
        );
        assert_eq!(events[4], StreamEvent::Done);
    }

    // ── 测试: 工具调用后跟文本 ──

    #[test]
    fn test_tool_call_then_text() {
        let events = parse_sse_lines(&[
            // tool_use block
            "event: content_block_start",
            r#"data: {"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"toolu_1","name":"search","input":{}}}"#,
            "",
            "event: content_block_delta",
            r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"q\":\"rust\"}"}}"#,
            "",
            "event: content_block_stop",
            r#"data: {"type":"content_block_stop","index":0}"#,
            "",
            // text block
            "event: content_block_start",
            r#"data: {"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}"#,
            "",
            "event: content_block_delta",
            r#"data: {"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"Found results"}}"#,
            "",
            "event: content_block_stop",
            r#"data: {"type":"content_block_stop","index":1}"#,
            "",
        ]);

        assert_eq!(events.len(), 4);
        assert_eq!(
            events[0],
            StreamEvent::ToolCallStart {
                id: "toolu_1".to_string(),
                name: "search".to_string(),
            }
        );
        assert_eq!(
            events[1],
            StreamEvent::ToolCallDelta {
                id: "toolu_1".to_string(),
                args_delta: "{\"q\":\"rust\"}".to_string(),
            }
        );
        assert_eq!(
            events[2],
            StreamEvent::ToolCallEnd {
                id: "toolu_1".to_string(),
            }
        );
        assert_eq!(
            events[3],
            StreamEvent::TextDelta {
                text: "Found results".to_string(),
            }
        );
    }

    // ── 测试: CR+LF 行尾处理 ──

    #[test]
    fn test_crlf_handling() {
        let events = parse_sse_lines(&[
            "event: message_stop\r",
            "data: {\"type\":\"message_stop\"}\r",
            "\r",
        ]);

        assert_eq!(events.len(), 1);
        assert_eq!(events[0], StreamEvent::Done);
    }

    // ── 测试: content_block_stop 非 tool_use 不产生 ToolCallEnd ──

    #[test]
    fn test_content_block_stop_text_no_event() {
        let events = parse_sse_lines(&[
            "event: content_block_start",
            r#"data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
            "",
            "event: content_block_stop",
            r#"data: {"type":"content_block_stop","index":0}"#,
            "",
        ]);

        // text block 的 start 和 stop 都不产生事件
        assert_eq!(events.len(), 0);
    }

    // ── 测试: message_start 无 usage 不产生事件 ──

    #[test]
    fn test_message_start_no_usage() {
        let events = parse_sse_lines(&[
            "event: message_start",
            r#"data: {"type":"message_start","message":{"id":"msg_001","type":"message","role":"assistant","content":[],"model":"claude-sonnet-4-6","usage":{"input_tokens":0,"output_tokens":0}}}"#,
            "",
        ]);

        assert_eq!(events.len(), 0);
    }

    // ── 测试: 工具参数缓冲区累积 ──

    #[test]
    fn test_tool_args_buffer_accumulation() {
        let mut parser = SseParser::new();

        // content_block_start: tool_use
        parser.parse_line("event: content_block_start");
        parser.parse_line(
            r#"data: {"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"t1","name":"f","input":{}}}"#,
        );
        parser.parse_line("");

        assert_eq!(parser.tool_args_buffer, "");

        // delta 1
        parser.parse_line("event: content_block_delta");
        parser.parse_line(
            r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"a\":"}}"#,
        );
        parser.parse_line("");

        assert_eq!(parser.tool_args_buffer, "{\"a\":");

        // delta 2
        parser.parse_line("event: content_block_delta");
        parser.parse_line(
            r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"1}"}}"#,
        );
        parser.parse_line("");

        assert_eq!(parser.tool_args_buffer, "{\"a\":1}");

        // content_block_stop 清理缓冲区
        parser.parse_line("event: content_block_stop");
        parser.parse_line(r#"data: {"type":"content_block_stop","index":0}"#);
        parser.parse_line("");

        assert_eq!(parser.tool_args_buffer, "");
        assert!(parser.current_block_type.is_none());
        assert!(parser.current_block_id.is_none());
    }
}
```

### 步骤 2: 修改 lib.rs 导出 sse 模块

- 文件: `crates/scode-provider-anthropic/src/lib.rs`
- 操作: 修改

修改后完整内容:

```rust
//! Anthropic Claude Provider for scode
//!
//! 实现 scode 与 Anthropic Messages API 的集成，包括：
//! - HTTP 客户端（认证、请求构建、发送）
//! - 请求/响应类型定义和转换
//! - SSE 流式响应解析

pub mod client;
pub mod sse;
pub mod types;

pub use client::AnthropicClient;
pub use sse::SseParser;
```

### 步骤 3: 确认 Cargo.toml 依赖

`crates/scode-provider-anthropic/Cargo.toml` 需追加 `async-stream` 和 `tokio-stream` 依赖（由 spec 15 创建的 Cargo.toml 基础上追加）。

workspace 根 `Cargo.toml` 追加:

```toml
async-stream = "0.3"
tokio-stream = "0.1"
```

crate `Cargo.toml` 追加:

```toml
async-stream.workspace = true
tokio-stream.workspace = true
```

修改后 `crates/scode-provider-anthropic/Cargo.toml` 完整内容:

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
async-stream.workspace = true
tokio-stream.workspace = true
scode-core.workspace = true
scode-config.workspace = true
scode-plugin.workspace = true

[dev-dependencies]
tokio = { workspace = true, features = ["full", "test-util"] }
```

- 预期结果: `cargo check -p scode-provider-anthropic` 通过

## 测试用例

| # | 测试名 | 输入 SSE | 预期 StreamEvent |
|---|--------|----------|-----------------|
| 1 | `test_text_delta` | text_delta "Hello", " world" | `[TextDelta("Hello"), TextDelta(" world")]` |
| 2 | `test_tool_call_full_sequence` | tool_use start + 2 个 input_json_delta + stop | `[ToolCallStart, ToolCallDelta, ToolCallDelta, ToolCallEnd]` |
| 3 | `test_thinking_delta` | thinking block + thinking_delta | `[ThinkingDelta("Let me think...")]` |
| 4 | `test_message_start_usage` | message_start 含 usage | `[Usage { input: 25, output: 1 }]` |
| 5 | `test_message_delta_usage` | message_delta 含 output_tokens | `[Usage { input: 0, output: 42 }]` |
| 6 | `test_message_stop` | message_stop | `[Done]` |
| 7 | `test_data_done_marker` | `data: [DONE]` | `[Done]` |
| 8 | `test_comment_lines_ignored` | `: comment` | `[]` (空) |
| 9 | `test_empty_lines` | 3 个空行 | `[]` (空) |
| 10 | `test_invalid_json_produces_error` | `data: {invalid}` | `[Error { message: "SSE JSON parse error: ..." }]` |
| 11 | `test_unknown_event_type_ignored` | ping 事件 | `[]` (空) |
| 12 | `test_full_conversation_stream` | 完整 message_start → text → message_delta → message_stop | `[Usage, TextDelta, TextDelta, Usage, Done]` |
| 13 | `test_tool_call_then_text` | tool_use block + text block | `[ToolCallStart, ToolCallDelta, ToolCallEnd, TextDelta]` |
| 14 | `test_crlf_handling` | CR+LF 行尾的 message_stop | `[Done]` |
| 15 | `test_content_block_stop_text_no_event` | text block start + stop | `[]` (空) |
| 16 | `test_message_start_no_usage` | usage 全为 0 | `[]` (空) |
| 17 | `test_tool_args_buffer_accumulation` | 2 个 input_json_delta | buffer 累积验证 + stop 后清理 |

## 验收标准
- `cargo check -p scode-provider-anthropic` 无错误无警告
- `cargo test -p scode-provider-anthropic` 全部通过（含 spec 15 和 spec 16 的测试）
- SSE 注释行和空行不产生事件
- 文本增量正确映射为 `TextDelta`
- 工具调用三阶段完整: `ToolCallStart` → `ToolCallDelta`(N 个) → `ToolCallEnd`
- 工具参数 JSON 片段在 delta 期间逐步累积到 `tool_args_buffer`
- 思考增量正确映射为 `ThinkingDelta`
- `message_stop` 产生 `Done`
- JSON 解析失败产生 `Error` 事件，不中断流
- `SseParser` 满足 `Send`（可在 async 上下文使用）

## 边界与异常
- **不完整的 JSON**: `parse_data` 返回 `StreamEvent::Error`，不中断后续解析
- **缺失的 delta.type**: `handle_content_block_delta` 返回 None
- **缺失的 content_block.type**: `handle_content_block_start` 返回 None
- **乱序事件**: 解析器依赖 `current_block_type` 等状态字段，如果 Anthropic API 发送乱序事件（如没有 start 直接来 delta），`current_block_id` 会是 None → 使用空字符串兜底
- **字节流中断**: `parse_stream` 中 `bytes_stream` 返回 Err → 产生 `ScodeError::NetworkError` 并终止流
- **UTF-8 解码失败**: 产生 `StreamEvent::Error` 并继续处理后续字节
- **超大 JSON 片段**: 无大小限制，依赖 serde_json 的内存管理
- **CR+LF vs LF**: `parse_line` 中 `trim_end_matches('\r')` 处理 Windows 风格换行
- **content_block_stop 没有对应的 start**: 清理状态后返回 None（不崩溃）
- **多个连续 tool_use 块**: 每个 start 会 `clear()` tool_args_buffer，确保不混淆

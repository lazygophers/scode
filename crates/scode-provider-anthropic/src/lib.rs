//! Anthropic Claude Provider for scode
//!
//! 实现 scode 与 Anthropic Messages API 的集成，包括：
//! - HTTP 客户端（认证、请求构建、发送）
//! - 请求/响应类型定义和转换
//! - SSE 流式响应解析

pub mod client;
pub mod sse;
pub mod tool_convert;
pub mod types;

pub use client::AnthropicClient;
pub use sse::SseParser;
pub use tool_convert::AnthropicToolConverter;

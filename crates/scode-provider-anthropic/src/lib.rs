//! Anthropic Claude Provider for scode
//!
//! 实现 scode 与 Anthropic Messages API 的集成，包括：
//! - HTTP 客户端（认证、请求构建、发送）
//! - 请求/响应类型定义和转换

pub mod client;
pub mod types;

pub use client::AnthropicClient;

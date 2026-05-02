//! scode 插件系统 trait 定义
//!
//! 定义 Plugin、LlmProvider、ToolProvider、Renderer trait。
//!
//! # 设计原则
//!
//! - 使用 Rust 原生 async trait（Rust 1.75+），不依赖 `async_trait` crate
//! - 所有 trait 方法中的错误统一使用 `scode_core::Result<T>`
//! - Plugin trait 要求 `Send + Sync`，确保线程安全
//! - 流式返回使用 `futures_core::Stream`

use std::pin::Pin;

use futures_core::Stream;

use scode_config::ScodeConfig;
use scode_core::Result;

use crate::types::{
    ChatOptions, HealthStatus, Message, ModelInfo, PluginMetadata, RenderedLine, StreamEvent,
    ToolDefinition, ToolResult,
};

// ──────────────────────────────────────────
// 基础 Plugin trait
// ──────────────────────────────────────────

/// 所有插件必须实现的基础 trait
///
/// 生命周期: 构造 → init() → start() → [运行中] → stop()
pub trait Plugin: Send + Sync {
    /// 返回插件元数据
    fn metadata(&self) -> &PluginMetadata;

    /// 初始化插件，接收全局配置
    ///
    /// 在此阶段读取配置、校验参数，但不启动后台任务。
    fn init(&mut self, config: &ScodeConfig) -> Result<()>;

    /// 启动插件
    ///
    /// 在此阶段启动后台任务、建立连接等。
    fn start(&mut self) -> Result<()>;

    /// 停止插件
    ///
    /// 释放资源、关闭连接、停止后台任务。
    fn stop(&mut self) -> Result<()>;

    /// 查询插件当前健康状态
    fn health(&self) -> HealthStatus;
}

// ──────────────────────────────────────────
// LLM Provider trait
// ──────────────────────────────────────────

/// LLM 服务提供者 trait
///
/// 实现者需同时实现 `Plugin` trait。
/// 使用 Rust 原生 async trait（1.75+），不依赖 async_trait crate。
pub trait LlmProvider: Plugin {
    /// 发送聊天请求，返回流式事件的异步 Stream
    ///
    /// 返回的 Stream 以 `StreamEvent::Done` 结束，中途错误通过
    /// `StreamEvent::Error` 或 `Result::Err` 传递。
    fn chat(
        &self,
        messages: &[Message],
        options: &ChatOptions,
    ) -> impl std::future::Future<
        Output = Result<Pin<Box<dyn Stream<Item = Result<StreamEvent>> + Send + 'static>>>,
    > + Send;

    /// 查询当前 Provider 支持的模型列表
    fn models(&self) -> impl std::future::Future<Output = Result<Vec<ModelInfo>>> + Send;

    /// 估算文本的 token 数量
    ///
    /// 不同 Provider 的 tokenizer 不同，此方法提供近似值。
    fn count_tokens(&self, text: &str) -> Result<usize>;
}

// ──────────────────────────────────────────
// Tool Provider trait
// ──────────────────────────────────────────

/// 工具提供者 trait
///
/// 实现者需同时实现 `Plugin` trait。
/// 一个 ToolProvider 可以提供多个工具。
pub trait ToolProvider: Plugin {
    /// 列出此 Provider 提供的所有工具定义
    fn tools(&self) -> Vec<ToolDefinition>;

    /// 执行指定的工具
    ///
    /// `tool_name` 必须是 `tools()` 返回的某个工具名称。
    /// `params` 为符合该工具 `input_schema` 的 JSON 值。
    fn execute(
        &self,
        tool_name: &str,
        params: serde_json::Value,
    ) -> impl std::future::Future<Output = Result<ToolResult>> + Send;
}

// ──────────────────────────────────────────
// Renderer trait
// ──────────────────────────────────────────

/// 渲染器 trait
///
/// 实现者需同时实现 `Plugin` trait。
/// 将文本内容渲染为带样式的行，供 TUI 显示。
pub trait Renderer: Plugin {
    /// 渲染内容为带样式的行列表
    fn render(&self, content: &str) -> Vec<RenderedLine>;

    /// 返回此渲染器支持的格式列表（如 ["markdown", "plain"]）
    fn supported_formats(&self) -> Vec<String>;
}

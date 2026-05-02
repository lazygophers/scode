//! scode-plugin: 插件 trait 与类型定义
//!
//! # 模块结构
//!
//! - [`types`] - 插件元数据、消息、流式事件、工具、渲染等类型
//! - [`traits`] - Plugin、LlmProvider、ToolProvider、Renderer trait
//! - [`registry`] - 插件注册表与生命周期管理

pub mod registry;
pub mod traits;
pub mod types;

// ──────────────────────────────────────────
// 重新导出常用类型
// ──────────────────────────────────────────

// Plugin type
pub use types::{ContentBlock, HealthStatus, Message, ModelInfo, PluginMetadata, PluginType, Role};

// LLM types
pub use types::{ChatOptions, StreamEvent};

// Tool types
pub use types::{ToolDefinition, ToolResult};

// Render types
pub use types::{RenderedLine, StyledSpan, TextStyle};

// Traits
pub use traits::{LlmProvider, Plugin, Renderer, ToolProvider};

// Registry
pub use registry::{
    LlmProviderPlugin, PluginEntry, PluginInstance, PluginRegistry, PluginState, RendererPlugin,
    ToolProviderPlugin,
};

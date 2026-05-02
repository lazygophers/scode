# 06-插件trait

## 元信息
- 依赖: [01-项目脚手架, 02-错误与日志, 03-配置模型]
- 产出:
  - `Cargo.toml`（修改，workspace.dependencies 添加 futures-core）
  - `crates/scode-plugin/Cargo.toml`（修改）
  - `crates/scode-plugin/src/lib.rs`（修改）
  - `crates/scode-plugin/src/types.rs`（新建）
  - `crates/scode-plugin/src/traits.rs`（新建）
- 预计代码行数: ~550
- 验收命令: `cargo test -p scode-plugin`

## 目标
定义 scode 插件系统的 trait 接口和相关类型，为后续插件注册表（spec 07）和具体插件实现提供类型基础。

## 约束
- MUST: 使用 Rust edition 2021，原生 async trait（Rust 1.75+），不使用 `async_trait` crate
- MUST: 流式返回使用 `futures_core::Stream`
- MUST: 所有 struct derive `Debug, Clone`，可序列化的加 `Serialize, Deserialize`
- MUST: 所有 trait 方法中的错误统一使用 `scode_core::Result<T>`
- MUST: Plugin trait 要求 `Send + Sync`
- MUST: Message 类型包含 role 和 content（简单版本，spec 10 细化）
- MUST NOT: 不包含插件注册表和生命周期管理（那是 spec 07）
- MUST NOT: 不包含具体插件实现（如 Anthropic provider）
- MUST NOT: 不引入本 spec 未列出的外部依赖
- 只修改以下文件: `Cargo.toml`, `crates/scode-plugin/Cargo.toml`, `crates/scode-plugin/src/lib.rs`, `crates/scode-plugin/src/types.rs`, `crates/scode-plugin/src/traits.rs`

## 前置知识

02-错误与日志 产出了 `ScodeError` 枚举，与本 spec 相关的变体：

```rust
#[derive(Debug, Error)]
pub enum ScodeError {
    #[error("plugin error: [{plugin}] {message}")]
    PluginError {
        plugin: String,
        message: String,
        #[source]
        source: Option<Box<dyn std::error::Error + Send + Sync>>,
    },

    #[error("provider error: [{provider}] {message}")]
    ProviderError {
        provider: String,
        message: String,
        #[source]
        source: Option<Box<dyn std::error::Error + Send + Sync>>,
    },
    // ...
}

pub type Result<T> = std::result::Result<T, ScodeError>;
```

03-配置模型 产出了 `ScodeConfig`，插件通过 `init(&mut self, config: &ScodeConfig)` 接收配置。

01-项目脚手架 产出了 `crates/scode-plugin/`，当前为空壳：

```
scode/
├── Cargo.toml                       # workspace 根，[workspace.dependencies]
├── crates/
│   ├── scode-core/
│   │   └── src/
│   │       ├── lib.rs
│   │       └── error.rs             # ScodeError, Result<T>
│   ├── scode-config/
│   │   └── src/
│   │       ├── lib.rs
│   │       └── model.rs             # ScodeConfig
│   └── scode-plugin/
│       ├── Cargo.toml               # 当前仅依赖 anyhow, async-trait, tracing
│       └── src/
│           └── lib.rs               # 空的 lib 入口
```

## 文件清单

| 文件路径 | 操作 | 说明 |
|---------|------|------|
| `Cargo.toml` | 修改 | `[workspace.dependencies]` 添加 `futures-core = "0.3.31"` |
| `crates/scode-plugin/Cargo.toml` | 修改 | 添加 scode-core, scode-config, serde, serde_json, futures-core, tokio 依赖 |
| `crates/scode-plugin/src/types.rs` | 新建 | 所有 struct/enum 类型定义 |
| `crates/scode-plugin/src/traits.rs` | 新建 | Plugin, LlmProvider, ToolProvider, Renderer trait 定义 |
| `crates/scode-plugin/src/lib.rs` | 修改 | 导出 types 和 traits 模块及其公共类型 |

## 数据结构

```rust
// crates/scode-plugin/src/types.rs

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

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
    TextDelta {
        text: String,
    },
    /// 工具调用开始
    ToolCallStart {
        id: String,
        name: String,
    },
    /// 工具调用参数增量
    ToolCallDelta {
        id: String,
        args_delta: String,
    },
    /// 工具调用结束
    ToolCallEnd {
        id: String,
    },
    /// 思考过程增量（extended thinking）
    ThinkingDelta {
        text: String,
    },
    /// token 用量统计
    Usage {
        input_tokens: u64,
        output_tokens: u64,
    },
    /// 错误事件
    Error {
        message: String,
    },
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
```

## 函数签名

```rust
// crates/scode-plugin/src/traits.rs

use std::pin::Pin;

use futures_core::Stream;

use scode_config::ScodeConfig;
use scode_core::Result;

use crate::types::{
    ChatOptions, HealthStatus, Message, ModelInfo, PluginMetadata,
    RenderedLine, StreamEvent, ToolDefinition, ToolResult,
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
    fn models(
        &self,
    ) -> impl std::future::Future<Output = Result<Vec<ModelInfo>>> + Send;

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
```

## 实现步骤

### 步骤 1: workspace 根添加 futures-core 依赖

- 文件: `Cargo.toml`
- 操作: 在 `[workspace.dependencies]` 的 `# 异步运行时` 区域追加一行

```toml
futures-core = "0.3.31"
```

追加后该区域变为：

```toml
# 异步运行时
tokio = { version = "1.52.1", features = ["full"] }
futures-core = "0.3.31"
```

- 预期结果: `cargo metadata` 可正常解析

### 步骤 2: 修改 scode-plugin 的 Cargo.toml

- 文件: `crates/scode-plugin/Cargo.toml`
- 内容:

```toml
[package]
name = "scode-plugin"
version = "0.0.1"
edition.workspace = true
license.workspace = true
repository.workspace = true
description = "Plugin trait and registry"

[dependencies]
scode-core = { workspace = true }
scode-config = { workspace = true }
serde = { workspace = true }
serde_json = { workspace = true }
futures-core = { workspace = true }
tracing = { workspace = true }

[dev-dependencies]
tokio = { workspace = true }
```

- 预期结果: `cargo check -p scode-plugin` 通过

### 步骤 3: 创建 types.rs

- 文件: `crates/scode-plugin/src/types.rs`
- 内容: 将上面「数据结构」节的代码完整写入

```rust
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
    TextDelta {
        text: String,
    },
    /// 工具调用开始
    ToolCallStart {
        id: String,
        name: String,
    },
    /// 工具调用参数增量
    ToolCallDelta {
        id: String,
        args_delta: String,
    },
    /// 工具调用结束
    ToolCallEnd {
        id: String,
    },
    /// 思考过程增量（extended thinking）
    ThinkingDelta {
        text: String,
    },
    /// token 用量统计
    Usage {
        input_tokens: u64,
        output_tokens: u64,
    },
    /// 错误事件
    Error {
        message: String,
    },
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

    // ── PluginType 序列化 ──

    #[test]
    fn test_plugin_type_serialize() {
        let json = serde_json::to_string(&PluginType::LlmProvider).unwrap();
        assert_eq!(json, r#""llm_provider""#);

        let json = serde_json::to_string(&PluginType::Tool).unwrap();
        assert_eq!(json, r#""tool""#);

        let json = serde_json::to_string(&PluginType::Renderer).unwrap();
        assert_eq!(json, r#""renderer""#);

        let json = serde_json::to_string(&PluginType::Knowledge).unwrap();
        assert_eq!(json, r#""knowledge""#);

        let json = serde_json::to_string(&PluginType::Extension).unwrap();
        assert_eq!(json, r#""extension""#);
    }

    #[test]
    fn test_plugin_type_deserialize() {
        let pt: PluginType = serde_json::from_str(r#""llm_provider""#).unwrap();
        assert_eq!(pt, PluginType::LlmProvider);

        let pt: PluginType = serde_json::from_str(r#""tool""#).unwrap();
        assert_eq!(pt, PluginType::Tool);
    }

    #[test]
    fn test_plugin_type_invalid_deserialize() {
        let result: std::result::Result<PluginType, _> =
            serde_json::from_str(r#""unknown_type""#);
        assert!(result.is_err());
    }

    // ── PluginMetadata ──

    #[test]
    fn test_plugin_metadata_roundtrip() {
        let meta = PluginMetadata {
            name: "provider-anthropic".to_string(),
            version: "0.1.0".to_string(),
            plugin_type: PluginType::LlmProvider,
            description: "Anthropic Claude provider".to_string(),
            author: "scode".to_string(),
            dependencies: vec![],
        };

        let json = serde_json::to_string(&meta).unwrap();
        let restored: PluginMetadata = serde_json::from_str(&json).unwrap();
        assert_eq!(meta, restored);
    }

    #[test]
    fn test_plugin_metadata_with_dependencies() {
        let meta = PluginMetadata {
            name: "tool-file-editor".to_string(),
            version: "0.1.0".to_string(),
            plugin_type: PluginType::Tool,
            description: "File editing tool".to_string(),
            author: "scode".to_string(),
            dependencies: vec!["provider-anthropic".to_string()],
        };

        assert_eq!(meta.dependencies.len(), 1);
        assert_eq!(meta.dependencies[0], "provider-anthropic");
    }

    // ── HealthStatus ──

    #[test]
    fn test_health_status_variants() {
        let healthy = HealthStatus::Healthy;
        assert_eq!(healthy, HealthStatus::Healthy);

        let degraded = HealthStatus::Degraded("rate limited".to_string());
        assert!(matches!(degraded, HealthStatus::Degraded(ref s) if s == "rate limited"));

        let unhealthy = HealthStatus::Unhealthy("connection refused".to_string());
        assert!(
            matches!(unhealthy, HealthStatus::Unhealthy(ref s) if s == "connection refused")
        );
    }

    // ── Message ──

    #[test]
    fn test_message_text_helper() {
        let msg = Message::text(Role::User, "Hello");
        assert_eq!(msg.role, Role::User);
        assert_eq!(msg.content.len(), 1);
        assert!(matches!(&msg.content[0], ContentBlock::Text { text } if text == "Hello"));
    }

    #[test]
    fn test_message_roundtrip() {
        let msg = Message {
            role: Role::Assistant,
            content: vec![
                ContentBlock::Text {
                    text: "Let me help.".to_string(),
                },
                ContentBlock::ToolUse {
                    id: "call_001".to_string(),
                    name: "read_file".to_string(),
                    input: serde_json::json!({"path": "/tmp/test.rs"}),
                },
            ],
        };

        let json = serde_json::to_string(&msg).unwrap();
        let restored: Message = serde_json::from_str(&json).unwrap();
        assert_eq!(msg, restored);
    }

    #[test]
    fn test_role_serialize() {
        assert_eq!(serde_json::to_string(&Role::System).unwrap(), r#""system""#);
        assert_eq!(serde_json::to_string(&Role::User).unwrap(), r#""user""#);
        assert_eq!(
            serde_json::to_string(&Role::Assistant).unwrap(),
            r#""assistant""#
        );
        assert_eq!(serde_json::to_string(&Role::Tool).unwrap(), r#""tool""#);
    }

    // ── StreamEvent ──

    #[test]
    fn test_stream_event_text_delta() {
        let event = StreamEvent::TextDelta {
            text: "Hello".to_string(),
        };
        let json = serde_json::to_string(&event).unwrap();
        assert!(json.contains(r#""type":"text_delta""#));
        assert!(json.contains(r#""text":"Hello""#));

        let restored: StreamEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(event, restored);
    }

    #[test]
    fn test_stream_event_tool_call_lifecycle() {
        let start = StreamEvent::ToolCallStart {
            id: "call_001".to_string(),
            name: "read_file".to_string(),
        };
        let delta = StreamEvent::ToolCallDelta {
            id: "call_001".to_string(),
            args_delta: r#"{"path":""#.to_string(),
        };
        let end = StreamEvent::ToolCallEnd {
            id: "call_001".to_string(),
        };

        // 各自都能序列化/反序列化
        for event in [&start, &delta, &end] {
            let json = serde_json::to_string(event).unwrap();
            let restored: StreamEvent = serde_json::from_str(&json).unwrap();
            assert_eq!(event, &restored);
        }
    }

    #[test]
    fn test_stream_event_done() {
        let event = StreamEvent::Done;
        let json = serde_json::to_string(&event).unwrap();
        assert!(json.contains(r#""type":"done""#));

        let restored: StreamEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(event, restored);
    }

    #[test]
    fn test_stream_event_usage() {
        let event = StreamEvent::Usage {
            input_tokens: 100,
            output_tokens: 50,
        };
        let json = serde_json::to_string(&event).unwrap();
        let restored: StreamEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(event, restored);
    }

    // ── ModelInfo ──

    #[test]
    fn test_model_info_roundtrip() {
        let info = ModelInfo {
            id: "claude-sonnet-4-6".to_string(),
            name: "Claude Sonnet 4.6".to_string(),
            max_context_tokens: 200_000,
            max_output_tokens: 8192,
        };

        let json = serde_json::to_string(&info).unwrap();
        let restored: ModelInfo = serde_json::from_str(&json).unwrap();
        assert_eq!(info, restored);
    }

    // ── ChatOptions ──

    #[test]
    fn test_chat_options_default() {
        let opts = ChatOptions::default();
        assert_eq!(opts.model, "claude-sonnet-4-6");
        assert_eq!(opts.max_tokens, Some(8192));
        assert!(opts.temperature.is_none());
        assert!(opts.system_prompt.is_none());
        assert!(opts.tools.is_empty());
    }

    #[test]
    fn test_chat_options_roundtrip() {
        let opts = ChatOptions {
            model: "claude-sonnet-4-6".to_string(),
            max_tokens: Some(4096),
            temperature: Some(0.7),
            system_prompt: Some("You are helpful.".to_string()),
            tools: vec![ToolDefinition {
                name: "read_file".to_string(),
                description: "Read a file".to_string(),
                input_schema: serde_json::json!({
                    "type": "object",
                    "properties": {
                        "path": {"type": "string"}
                    },
                    "required": ["path"]
                }),
            }],
        };

        let json = serde_json::to_string(&opts).unwrap();
        let restored: ChatOptions = serde_json::from_str(&json).unwrap();
        assert_eq!(opts, restored);
    }

    #[test]
    fn test_chat_options_skip_none_serialization() {
        let opts = ChatOptions::default();
        let json = serde_json::to_string(&opts).unwrap();
        // temperature 为 None 时不出现在 JSON 中
        assert!(!json.contains("temperature"));
        // system_prompt 为 None 时不出现在 JSON 中
        assert!(!json.contains("system_prompt"));
        // tools 为空时不出现在 JSON 中
        assert!(!json.contains("tools"));
    }

    // ── ToolDefinition & ToolResult ──

    #[test]
    fn test_tool_definition_roundtrip() {
        let tool = ToolDefinition {
            name: "execute_shell".to_string(),
            description: "Execute a shell command".to_string(),
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "command": {"type": "string"},
                    "timeout_ms": {"type": "integer"}
                },
                "required": ["command"]
            }),
        };

        let json = serde_json::to_string(&tool).unwrap();
        let restored: ToolDefinition = serde_json::from_str(&json).unwrap();
        assert_eq!(tool, restored);
    }

    #[test]
    fn test_tool_result_success() {
        let result = ToolResult {
            success: true,
            output: "file content here".to_string(),
            data: Some(serde_json::json!({"lines": 42})),
        };

        let json = serde_json::to_string(&result).unwrap();
        let restored: ToolResult = serde_json::from_str(&json).unwrap();
        assert_eq!(result, restored);
    }

    #[test]
    fn test_tool_result_error() {
        let result = ToolResult {
            success: false,
            output: "file not found: /tmp/missing.rs".to_string(),
            data: None,
        };

        assert!(!result.success);
        let json = serde_json::to_string(&result).unwrap();
        // data 为 None 时不出现在 JSON 中
        assert!(!json.contains(r#""data""#));
    }

    // ── 渲染类型 ──

    #[test]
    fn test_text_style_default() {
        let style = TextStyle::default();
        assert!(style.fg.is_none());
        assert!(style.bg.is_none());
        assert!(!style.bold);
        assert!(!style.italic);
        assert!(!style.underline);
        assert!(!style.strikethrough);
    }

    #[test]
    fn test_styled_span_plain() {
        let span = StyledSpan::plain("hello");
        assert_eq!(span.text, "hello");
        assert_eq!(span.style, TextStyle::default());
    }

    #[test]
    fn test_styled_span_styled() {
        let style = TextStyle {
            fg: Some(196), // red
            bg: None,
            bold: true,
            italic: false,
            underline: false,
            strikethrough: false,
        };
        let span = StyledSpan::styled("error", style.clone());
        assert_eq!(span.text, "error");
        assert_eq!(span.style.fg, Some(196));
        assert!(span.style.bold);
    }

    #[test]
    fn test_rendered_line_plain() {
        let line = RenderedLine::plain("hello world");
        assert_eq!(line.spans.len(), 1);
        assert_eq!(line.spans[0].text, "hello world");
    }

    #[test]
    fn test_rendered_line_from_spans() {
        let spans = vec![
            StyledSpan::styled(
                "fn ",
                TextStyle {
                    fg: Some(33), // blue
                    bold: true,
                    ..TextStyle::default()
                },
            ),
            StyledSpan::styled(
                "main",
                TextStyle {
                    fg: Some(220), // yellow
                    ..TextStyle::default()
                },
            ),
            StyledSpan::plain("() {}"),
        ];
        let line = RenderedLine::from_spans(spans);
        assert_eq!(line.spans.len(), 3);
        assert_eq!(line.spans[0].text, "fn ");
        assert!(line.spans[0].style.bold);
        assert_eq!(line.spans[1].text, "main");
        assert_eq!(line.spans[2].text, "() {}");
        assert_eq!(line.spans[2].style, TextStyle::default());
    }

    // ── ContentBlock ──

    #[test]
    fn test_content_block_text_roundtrip() {
        let block = ContentBlock::Text {
            text: "Hello".to_string(),
        };
        let json = serde_json::to_string(&block).unwrap();
        assert!(json.contains(r#""type":"text""#));
        let restored: ContentBlock = serde_json::from_str(&json).unwrap();
        assert_eq!(block, restored);
    }

    #[test]
    fn test_content_block_tool_use_roundtrip() {
        let block = ContentBlock::ToolUse {
            id: "call_001".to_string(),
            name: "read_file".to_string(),
            input: serde_json::json!({"path": "/tmp/test.rs"}),
        };
        let json = serde_json::to_string(&block).unwrap();
        assert!(json.contains(r#""type":"tool_use""#));
        let restored: ContentBlock = serde_json::from_str(&json).unwrap();
        assert_eq!(block, restored);
    }

    #[test]
    fn test_content_block_tool_result_roundtrip() {
        let block = ContentBlock::ToolResult {
            tool_use_id: "call_001".to_string(),
            content: "file contents".to_string(),
            is_error: false,
        };
        let json = serde_json::to_string(&block).unwrap();
        assert!(json.contains(r#""type":"tool_result""#));
        let restored: ContentBlock = serde_json::from_str(&json).unwrap();
        assert_eq!(block, restored);
    }
}
```

### 步骤 4: 创建 traits.rs

- 文件: `crates/scode-plugin/src/traits.rs`
- 内容: 将上面「函数签名」节的代码完整写入

```rust
//! scode 插件系统 trait 定义
//!
//! 定义 Plugin, LlmProvider, ToolProvider, Renderer 四个核心 trait。
//! 使用 Rust 原生 async trait（1.75+），不依赖 async_trait crate。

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
```

### 步骤 5: 修改 lib.rs 导出模块

- 文件: `crates/scode-plugin/src/lib.rs`
- 内容:

```rust
//! scode-plugin: 插件 trait 与类型定义
//!
//! 定义插件系统的核心 trait（Plugin, LlmProvider, ToolProvider, Renderer）
//! 和相关数据类型。不包含插件注册表和生命周期管理（见 spec 07）。

pub mod traits;
pub mod types;

// 重导出核心类型，方便调用方直接使用
pub use traits::{LlmProvider, Plugin, Renderer, ToolProvider};
pub use types::{
    ChatOptions, ContentBlock, HealthStatus, Message, ModelInfo, PluginMetadata, PluginType,
    RenderedLine, Role, StreamEvent, StyledSpan, TextStyle, ToolDefinition, ToolResult,
};
```

- 预期结果: `cargo check -p scode-plugin` 通过，外部 crate 可通过 `scode_plugin::Plugin` 等访问

## 测试用例

| # | 测试名 | 输入 | 断言 |
|---|--------|------|------|
| 1 | `test_plugin_type_serialize` | 所有 PluginType 变体 | JSON 序列化为 snake_case 字符串 |
| 2 | `test_plugin_type_deserialize` | snake_case 字符串 | 反序列化为正确的 PluginType 变体 |
| 3 | `test_plugin_type_invalid_deserialize` | `"unknown_type"` | 返回 Err |
| 4 | `test_plugin_metadata_roundtrip` | 完整 PluginMetadata | 序列化后反序列化一致 |
| 5 | `test_plugin_metadata_with_dependencies` | 含 dependencies 的元数据 | dependencies 正确 |
| 6 | `test_health_status_variants` | 三种 HealthStatus | 模式匹配正确 |
| 7 | `test_message_text_helper` | `Message::text(User, "Hello")` | role 和 content 正确 |
| 8 | `test_message_roundtrip` | 含 Text + ToolUse 的消息 | 序列化后反序列化一致 |
| 9 | `test_role_serialize` | 四种 Role | JSON 序列化为 lowercase 字符串 |
| 10 | `test_stream_event_text_delta` | TextDelta 事件 | JSON 含正确的 type tag |
| 11 | `test_stream_event_tool_call_lifecycle` | Start/Delta/End 事件 | 各自序列化/反序列化正确 |
| 12 | `test_stream_event_done` | Done 事件 | JSON 含 `"type":"done"` |
| 13 | `test_stream_event_usage` | Usage 事件 | token 数值正确 |
| 14 | `test_model_info_roundtrip` | ModelInfo | 序列化后反序列化一致 |
| 15 | `test_chat_options_default` | `ChatOptions::default()` | 默认值正确 |
| 16 | `test_chat_options_roundtrip` | 含所有字段的 ChatOptions | 序列化后反序列化一致 |
| 17 | `test_chat_options_skip_none_serialization` | 默认 ChatOptions | None 字段不出现在 JSON 中 |
| 18 | `test_tool_definition_roundtrip` | ToolDefinition | 序列化后反序列化一致 |
| 19 | `test_tool_result_success` | 成功的 ToolResult（含 data） | 序列化后反序列化一致 |
| 20 | `test_tool_result_error` | 失败的 ToolResult（data=None） | success=false，data 不出现在 JSON 中 |
| 21 | `test_text_style_default` | `TextStyle::default()` | 所有字段为 None/false |
| 22 | `test_styled_span_plain` | `StyledSpan::plain("hello")` | text 和 style 正确 |
| 23 | `test_styled_span_styled` | 带颜色和粗体的 span | style 字段正确 |
| 24 | `test_rendered_line_plain` | `RenderedLine::plain(...)` | 单 span，文本正确 |
| 25 | `test_rendered_line_from_spans` | 多段带样式 span | spans 数量和内容正确 |
| 26 | `test_content_block_text_roundtrip` | Text ContentBlock | JSON 含 `"type":"text"` |
| 27 | `test_content_block_tool_use_roundtrip` | ToolUse ContentBlock | JSON 含 `"type":"tool_use"` |
| 28 | `test_content_block_tool_result_roundtrip` | ToolResult ContentBlock | JSON 含 `"type":"tool_result"` |

## 验收标准

```bash
# 1. 编译通过
cargo check -p scode-plugin

# 2. 全部测试通过
cargo test -p scode-plugin

# 预期输出（28 个测试全部 ok）:
# running 28 tests
# test types::tests::test_chat_options_default ... ok
# test types::tests::test_chat_options_roundtrip ... ok
# test types::tests::test_chat_options_skip_none_serialization ... ok
# test types::tests::test_content_block_text_roundtrip ... ok
# test types::tests::test_content_block_tool_result_roundtrip ... ok
# test types::tests::test_content_block_tool_use_roundtrip ... ok
# test types::tests::test_health_status_variants ... ok
# test types::tests::test_message_roundtrip ... ok
# test types::tests::test_message_text_helper ... ok
# test types::tests::test_model_info_roundtrip ... ok
# test types::tests::test_plugin_metadata_roundtrip ... ok
# test types::tests::test_plugin_metadata_with_dependencies ... ok
# test types::tests::test_plugin_type_deserialize ... ok
# test types::tests::test_plugin_type_invalid_deserialize ... ok
# test types::tests::test_plugin_type_serialize ... ok
# test types::tests::test_rendered_line_from_spans ... ok
# test types::tests::test_rendered_line_plain ... ok
# test types::tests::test_role_serialize ... ok
# test types::tests::test_stream_event_done ... ok
# test types::tests::test_stream_event_text_delta ... ok
# test types::tests::test_stream_event_tool_call_lifecycle ... ok
# test types::tests::test_stream_event_usage ... ok
# test types::tests::test_styled_span_plain ... ok
# test types::tests::test_styled_span_styled ... ok
# test types::tests::test_text_style_default ... ok
# test types::tests::test_tool_definition_roundtrip ... ok
# test types::tests::test_tool_result_error ... ok
# test types::tests::test_tool_result_success ... ok
#
# test result: ok. 28 passed; 0 failed; 0 ignored

# 3. Clippy 无警告
cargo clippy -p scode-plugin -- -D warnings
```

## 边界与异常

| 场景 | 处理方式 |
|------|----------|
| Plugin::init() 配置校验失败 | 返回 `Err(ScodeError::PluginError { ... })`，插件不进入 started 状态 |
| Plugin::start() 连接失败 | 返回 `Err(ScodeError::PluginError { ... })`，可重试 |
| Plugin::stop() 重复调用 | 实现者应幂等处理，不应 panic |
| LlmProvider::chat() 网络超时 | 返回 `Err(ScodeError::ProviderError { ... })`，由调用方决定重试 |
| LlmProvider::chat() 流中途断开 | Stream 产生 `StreamEvent::Error` 后结束，或直接 yield `Err(...)` |
| LlmProvider::count_tokens() 无 tokenizer | 返回 `Err(ScodeError::PluginError { ... })`，调用方可 fallback 到估算 |
| ToolProvider::execute() 未知工具名 | 返回 `Err(ScodeError::PluginError { plugin, message: "unknown tool: ..." })` |
| ToolProvider::execute() 参数校验失败 | 返回 `Err(ScodeError::PluginError { ... })`，含具体校验错误信息 |
| Renderer::render() 空字符串 | 返回空 `Vec<RenderedLine>`（合法输入） |
| Renderer::render() 非 UTF-8 字符 | Rust `&str` 保证 UTF-8，不会出现；二进制内容需调用方预处理 |
| PluginType 反序列化未知值 | serde 返回错误，调用方需处理 |
| PluginMetadata 循环依赖 | 本 spec 不校验（spec 07 插件注册表负责检测） |
| 原生 async trait 的 dyn 分发 | `LlmProvider` 使用 RPITIT（`impl Future`），不支持 `dyn LlmProvider`；如需动态分发，spec 07 可引入 wrapper |

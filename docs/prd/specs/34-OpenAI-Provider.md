# 34-OpenAI-Provider

## 元信息
- 依赖: [06-插件trait, 07-插件注册表, 09-ToolUse协议, 12-token计数, 14-重试机制, 32-LLM调用链端到端串联]
- 产出:
  - `crates/scode-provider-openai/Cargo.toml`（新建）
  - `crates/scode-provider-openai/src/lib.rs`（新建）
  - `crates/scode-provider-openai/src/provider.rs`（新建）
  - `crates/scode-provider-openai/src/client.rs`（新建）
  - `crates/scode-provider-openai/src/sse.rs`（新建）
  - `crates/scode-provider-openai/src/types.rs`（新建）
  - `crates/scode-provider-openai/src/tool_convert.rs`（新建）
  - `crates/scode/src/startup.rs`（修改，添加 openai 注册分支）
  - `Cargo.toml`（修改，添加 workspace member）
- 预计代码行数: ~800
- 验收命令: `cargo test -p scode-provider-openai`

## 目标

实现 OpenAI Chat Completions API 的 `LlmProvider` 插件，支持 gpt-4o、gpt-4o-mini 等模型。与 Anthropic Provider（spec 18）共享 `scode-plugin` 接口（`Plugin` + `LlmProvider` trait），通过独立 crate 隔离 API 差异。

## 约束

- MUST: 实现 `Plugin` trait 的全部 5 个方法（metadata, init, start, stop, health）
- MUST: 实现 `LlmProvider` trait 的全部 3 个方法（chat, models, count_tokens）
- MUST: 支持 SSE 流式响应，正确处理 `data: [DONE]` 结束标记
- MUST: 支持 function calling / `tool_choice` 参数转换
- MUST: 使用 `RetryExecutor` 处理重试（来自 spec 14）
- MUST: 提供 `create_openai_provider()` 工厂函数和 `register_openai()` 注册函数
- MUST: `startup.rs` 在 `provider_type == "openai"` 时调用 `register_openai()`
- MUST: 与 Anthropic Provider 共享 `scode-plugin` 接口，不引入新 trait
- MUST: `OpenAiProvider` 满足 `Send + Sync`
- MUST: 测试使用 mock HTTP 响应，不发送真实 API 请求
- MUST: 内置模型信息（gpt-4o, gpt-4o-mini, gpt-4-turbo）
- MUST NOT: 修改 `scode-plugin` 中已有的 trait 定义
- MUST NOT: 引入本 spec 未列出的外部依赖
- 只修改以下文件: 见产出列表

## 关键差异（vs Anthropic Provider）

| 维度 | OpenAI | Anthropic |
|------|--------|-----------|
| 认证头 | `Authorization: Bearer <key>` | `x-api-key: <key>` |
| API 端点 | `POST /v1/chat/completions` | `POST /v1/messages` |
| 请求格式 | `{ model, messages, stream: true, tools }` | `{ model, messages, stream: true, max_tokens }` |
| 流式结束标记 | `data: [DONE]` | `event: message_stop` |
| 工具调用格式 | `function` 字段 + `tool_calls` 数组 | `tool_use` content block |
| tool_choice | `"auto"` / `"none"` / `{"type":"function","function":{"name":"..."}}` | `"auto"` / `"any"` / `{"type":"tool","name":"..."}` |
| token 计数 | tiktoken（可选）或 `EstimateCounter` | `EstimateCounter` |
| 消息角色 | `system` / `user` / `assistant` / `tool` | `user` / `assistant`（system 单独传） |

## 前置知识

06-插件trait 产出了核心 trait（位于 `crates/scode-plugin/src/traits.rs`）：

```rust
pub trait Plugin: Send + Sync {
    fn metadata(&self) -> &PluginMetadata;
    fn init(&mut self, config: &ScodeConfig) -> Result<()>;
    fn start(&mut self) -> Result<()>;
    fn stop(&mut self) -> Result<()>;
    fn health(&self) -> HealthStatus;
}

pub trait LlmProvider: Plugin {
    fn chat(
        &self,
        messages: &[Message],
        options: &ChatOptions,
    ) -> impl std::future::Future<
        Output = Result<Pin<Box<dyn Stream<Item = Result<StreamEvent>> + Send + 'static>>>,
    > + Send;

    fn models(
        &self,
    ) -> impl std::future::Future<Output = Result<Vec<ModelInfo>>> + Send;

    fn count_tokens(&self, text: &str) -> Result<usize>;
}
```

07-插件注册表 产出了注册机制：

```rust
pub enum PluginInstance {
    Base(Box<dyn Plugin>),
    Llm(Box<dyn LlmProviderPlugin>),
    Tool(Box<dyn ToolProviderPlugin>),
    Render(Box<dyn RendererPlugin>),
}

pub trait LlmProviderPlugin: Plugin {
    fn chat_boxed(
        &self,
        messages: &[Message],
        options: &ChatOptions,
    ) -> Pin<Box<dyn Future<Output = Result<Pin<Box<dyn Stream<Item = Result<StreamEvent>> + Send + 'static>>>> + Send + '_>>;

    fn models_boxed(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<ModelInfo>>> + Send + '_>>;

    fn count_tokens(&self, text: &str) -> Result<usize>;
}
```

03-配置模型 产出了配置结构：

```rust
pub struct ScodeConfig {
    pub providers: HashMap<String, ProviderConfig>,
    pub retry: RetryConfig,
    // ...
}

pub struct ProviderConfig {
    pub api_key: String,
    pub base_url: Option<String>,
    pub models: Vec<String>,
    pub max_tokens: Option<u32>,
}
```

06-插件trait 产出了类型定义：

```rust
pub struct PluginMetadata {
    pub name: String,
    pub version: String,
    pub plugin_type: PluginType,
    pub description: String,
    pub dependencies: Vec<String>,
}

pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub max_context_tokens: usize,
    pub max_output_tokens: usize,
}

pub struct ChatOptions {
    pub model: String,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f64>,
    pub system_prompt: Option<String>,
    pub tools: Vec<ToolDefinition>,
}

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

14-重试机制 产出了 `RetryExecutor`：

```rust
pub struct RetryExecutor {
    policy: RetryPolicy,
    bus: Option<Arc<MessageBus>>,
    cancel_token: Option<CancellationToken>,
}

impl RetryExecutor {
    pub fn new(policy: RetryPolicy) -> Self;
    pub async fn execute<F, Fut, T>(&self, operation: F) -> Result<T>
    where
        F: Fn() -> Fut,
        Fut: Future<Output = Result<T>>;
}
```

12-token计数 产出了 `EstimateCounter`：

```rust
pub struct EstimateCounter { chars_per_token: f64 }

impl EstimateCounter {
    pub fn new(chars_per_token: f64) -> Self;
}

impl Default for EstimateCounter {
    fn default() -> Self { Self { chars_per_token: 4.0 } }
}

impl TokenCounter for EstimateCounter {
    fn count(&self, text: &str) -> Result<usize>;
}
```

## 文件清单

| 文件路径 | 操作 | 说明 |
|---------|------|------|
| `Cargo.toml` | 修改 | `[workspace.members]` 添加 `crates/scode-provider-openai` |
| `crates/scode-provider-openai/Cargo.toml` | 新建 | crate 配置及依赖 |
| `crates/scode-provider-openai/src/lib.rs` | 新建 | 模块导出和注册入口 |
| `crates/scode-provider-openai/src/types.rs` | 新建 | OpenAI API 请求/响应类型 |
| `crates/scode-provider-openai/src/client.rs` | 新建 | HTTP 客户端封装 |
| `crates/scode-provider-openai/src/sse.rs` | 新建 | SSE 流式解析器 |
| `crates/scode-provider-openai/src/tool_convert.rs` | 新建 | scode ↔ OpenAI 工具格式转换 |
| `crates/scode-provider-openai/src/provider.rs` | 新建 | `OpenAiProvider` 实现 |
| `crates/scode/src/startup.rs` | 修改 | `provider_type == "openai"` 注册分支 |

## 数据结构

### OpenAI API 请求/响应类型

```rust
// crates/scode-provider-openai/src/types.rs

use serde::{Deserialize, Serialize};

/// OpenAI Chat Completion 请求体
#[derive(Debug, Serialize)]
pub struct ChatCompletionRequest {
    pub model: String,
    pub messages: Vec<OpenAiMessage>,
    pub stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<OpenAiTool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_choice: Option<serde_json::Value>,
}

/// OpenAI 消息格式
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenAiMessage {
    pub role: String,
    pub content: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<OpenAiToolCall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

/// OpenAI 工具定义
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenAiTool {
    #[serde(rename = "type")]
    pub tool_type: String,  // 固定 "function"
    pub function: OpenAiFunction,
}

/// OpenAI 函数定义
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenAiFunction {
    pub name: String,
    pub description: String,
    pub parameters: serde_json::Value,
}

/// OpenAI 工具调用（响应中）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenAiToolCall {
    pub id: String,
    #[serde(rename = "type")]
    pub call_type: String,  // "function"
    pub function: OpenAiFunctionCall,
}

/// OpenAI 函数调用详情
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenAiFunctionCall {
    pub name: String,
    pub arguments: String,  // JSON 字符串
}

/// SSE 流式 chunk
#[derive(Debug, Deserialize)]
pub struct ChatCompletionChunk {
    pub id: String,
    pub choices: Vec<ChunkChoice>,
    #[serde(default)]
    pub usage: Option<ChunkUsage>,
}

#[derive(Debug, Deserialize)]
pub struct ChunkChoice {
    pub delta: ChunkDelta,
    pub finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ChunkDelta {
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub tool_calls: Option<Vec<ChunkToolCall>>,
}

#[derive(Debug, Deserialize)]
pub struct ChunkToolCall {
    pub index: u32,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub function: Option<ChunkFunctionCall>,
}

#[derive(Debug, Deserialize)]
pub struct ChunkFunctionCall {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub arguments: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ChunkUsage {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
}
```

### HTTP 客户端

```rust
// crates/scode-provider-openai/src/client.rs

use reqwest::Client;
use scode_core::Result;

/// OpenAI HTTP 客户端
pub struct OpenAiClient {
    http: Client,
    api_key: String,
    base_url: String,
}

impl OpenAiClient {
    /// 创建客户端
    ///
    /// base_url 默认 "https://api.openai.com"
    pub fn new(api_key: &str, base_url: Option<&str>) -> Self;

    /// 发送 Chat Completion 请求（stream: true）
    ///
    /// 返回原始 reqwest::Response，由调用方（SSE 解析器）处理流。
    /// 请求头:
    ///   - Authorization: Bearer <api_key>
    ///   - Content-Type: application/json
    pub async fn send_chat_request(
        &self,
        request: &ChatCompletionRequest,
    ) -> Result<reqwest::Response>;
}
```

### SSE 解析器

```rust
// crates/scode-provider-openai/src/sse.rs

use std::pin::Pin;
use futures_core::Stream;
use scode_core::Result;
use scode_plugin::types::StreamEvent;

/// OpenAI SSE 流解析器
pub struct OpenAiSseParser;

impl OpenAiSseParser {
    /// 将 HTTP 响应转换为 StreamEvent 流
    ///
    /// 解析逻辑:
    /// 1. 按行读取响应 body
    /// 2. 跳过空行和注释行（以 `:` 开头）
    /// 3. 解析 `data: ` 前缀
    /// 4. `data: [DONE]` → 发出 StreamEvent::Done
    /// 5. 其余 JSON 解析为 ChatCompletionChunk
    /// 6. delta.content → StreamEvent::TextDelta
    /// 7. delta.tool_calls → StreamEvent::ToolCallStart / ToolCallDelta / ToolCallEnd
    /// 8. usage → StreamEvent::Usage
    pub fn parse_stream(
        response: reqwest::Response,
    ) -> Pin<Box<dyn Stream<Item = Result<StreamEvent>> + Send>>;
}
```

### 工具格式转换

```rust
// crates/scode-provider-openai/src/tool_convert.rs

use scode_core::Result;
use scode_plugin::types::ToolDefinition;
use crate::types::{OpenAiTool, OpenAiToolCall};

/// scode ↔ OpenAI 工具格式转换器
pub struct OpenAiToolConverter;

impl OpenAiToolConverter {
    /// 将 scode ToolDefinition 列表转换为 OpenAI tools 格式
    ///
    /// ToolDefinition { name, description, input_schema }
    /// → OpenAiTool { type: "function", function: { name, description, parameters: input_schema } }
    pub fn to_openai_tools(tools: &[ToolDefinition]) -> Vec<OpenAiTool>;

    /// 将 OpenAI tool_calls 响应转换为 scode StreamEvent 序列
    ///
    /// OpenAiToolCall { id, function: { name, arguments } }
    /// → [ToolCallStart { id, name }, ToolCallDelta { id, args_delta }, ToolCallEnd { id }]
    pub fn convert_tool_calls(tool_calls: &[OpenAiToolCall]) -> Vec<StreamEvent>;

    /// 将 scode ToolResult 转换为 OpenAI tool 消息格式
    pub fn tool_result_to_message(
        tool_call_id: &str,
        result: &scode_plugin::types::ToolResult,
    ) -> OpenAiMessage;
}
```

### Provider 主体

```rust
// crates/scode-provider-openai/src/provider.rs

use std::pin::Pin;
use futures_core::Stream;
use scode_config::ScodeConfig;
use scode_core::{Result, ScodeError};
use scode_llm::retry::{RetryExecutor, RetryPolicy};
use scode_llm::token_count::{EstimateCounter, TokenCounter};
use scode_plugin::registry::{PluginInstance, PluginRegistry};
use scode_plugin::traits::{LlmProvider, Plugin};
use scode_plugin::types::{
    ChatOptions, HealthStatus, Message, ModelInfo, PluginMetadata, PluginType, StreamEvent,
};

use crate::client::OpenAiClient;
use crate::sse::OpenAiSseParser;
use crate::tool_convert::OpenAiToolConverter;
use crate::types::ChatCompletionRequest;

// ──────────────────────────────────────────
// 常量与辅助
// ──────────────────────────────────────────

const PROVIDER_NAME: &str = "openai";
const PROVIDER_VERSION: &str = env!("CARGO_PKG_VERSION");
const DEFAULT_MAX_TOKENS: u32 = 4096;

/// 返回内置的 OpenAI 模型列表
fn default_models() -> Vec<ModelInfo> {
    vec![
        ModelInfo {
            id: "gpt-4o".to_string(),
            name: "GPT-4o".to_string(),
            max_context_tokens: 128_000,
            max_output_tokens: 16_384,
        },
        ModelInfo {
            id: "gpt-4o-mini".to_string(),
            name: "GPT-4o Mini".to_string(),
            max_context_tokens: 128_000,
            max_output_tokens: 16_384,
        },
        ModelInfo {
            id: "gpt-4-turbo".to_string(),
            name: "GPT-4 Turbo".to_string(),
            max_context_tokens: 128_000,
            max_output_tokens: 4_096,
        },
    ]
}

/// Provider 内部运行状态
#[derive(Debug, Clone, PartialEq, Eq)]
enum ProviderState {
    Created,
    Initialized,
    Running,
    Stopped,
}

/// OpenAI LLM Provider
///
/// 组合 OpenAiClient（HTTP）、OpenAiSseParser（SSE 流式解析）、OpenAiToolConverter（工具格式转换），
/// 实现 Plugin + LlmProvider trait。
pub struct OpenAiProvider {
    metadata: PluginMetadata,
    client: Option<OpenAiClient>,
    state: ProviderState,
    models: Vec<ModelInfo>,
    token_counter: EstimateCounter,
    retry_policy: Option<RetryPolicy>,
    default_max_tokens: u32,
}
```

## 函数签名

```rust
// crates/scode-provider-openai/src/provider.rs

impl OpenAiProvider {
    /// 将 scode Message 列表转换为 OpenAI API 的 messages 数组
    ///
    /// 角色映射:
    /// - Role::User → "user"
    /// - Role::Assistant → "assistant"
    /// - Role::System → "system"（OpenAI 原生支持 system 角色）
    ///
    /// 注意: 与 Anthropic 不同，OpenAI 的 system 消息直接放在 messages 中，
    /// 不需要提取到单独的 system 参数。ChatOptions.system_prompt 也作为
    /// system 消息插入到 messages 最前面。
    fn convert_messages(
        messages: &[Message],
        system_prompt: Option<&str>,
    ) -> Vec<crate::types::OpenAiMessage>;

    /// 构建 ChatCompletionRequest
    fn build_request(
        &self,
        messages: &[Message],
        options: &ChatOptions,
    ) -> ChatCompletionRequest;
}

impl Plugin for OpenAiProvider {
    fn metadata(&self) -> &PluginMetadata;

    /// 从 ScodeConfig 读取 openai provider 配置
    ///
    /// 1. 从 config.providers["openai"] 获取 ProviderConfig
    /// 2. 校验 api_key 非空
    /// 3. 创建 OpenAiClient
    /// 4. 根据 ProviderConfig.models 过滤可用模型
    /// 5. 从 config.retry 创建 RetryPolicy
    fn init(&mut self, config: &ScodeConfig) -> Result<()>;

    fn start(&mut self) -> Result<()>;
    fn stop(&mut self) -> Result<()>;
    fn health(&self) -> HealthStatus;
}

impl LlmProvider for OpenAiProvider {
    /// 发送聊天请求，返回 StreamEvent 流
    ///
    /// 流程:
    /// 1. build_request() → ChatCompletionRequest
    /// 2. 如有 tools，OpenAiToolConverter::to_openai_tools() → tools 字段
    /// 3. RetryExecutor 包装 HTTP 请求
    /// 4. OpenAiClient::send_chat_request() → Response
    /// 5. OpenAiSseParser::parse_stream(response) → Stream<StreamEvent>
    async fn chat(
        &self,
        messages: &[Message],
        options: &ChatOptions,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<StreamEvent>> + Send + 'static>>>;

    async fn models(&self) -> Result<Vec<ModelInfo>>;

    fn count_tokens(&self, text: &str) -> Result<usize>;
}

/// 创建未初始化的 OpenAiProvider 实例
pub fn create_openai_provider() -> OpenAiProvider;

/// 创建 OpenAiProvider 并注册到 PluginRegistry
///
/// 1. create_openai_provider()
/// 2. Plugin::init(&mut provider, config)
/// 3. registry.register(PluginInstance::Llm(Box::new(provider)))
pub fn register_openai(registry: &mut PluginRegistry, config: &ScodeConfig) -> Result<()>;
```

## 实现步骤

### 步骤 1: 创建 Cargo.toml

`crates/scode-provider-openai/Cargo.toml`：

```toml
[package]
name = "scode-provider-openai"
version = "0.1.0"
edition = "2021"

[dependencies]
scode-core = { path = "../scode-core" }
scode-config = { path = "../scode-config" }
scode-plugin = { path = "../scode-plugin" }
scode-llm = { path = "../scode-llm" }

serde = { workspace = true }
serde_json = { workspace = true }
tokio = { workspace = true, features = ["rt", "macros"] }
futures-core = { workspace = true }
tracing = { workspace = true }
reqwest = { workspace = true }

[dev-dependencies]
tokio = { workspace = true, features = ["rt-multi-thread", "macros"] }
futures = { workspace = true }
wiremock = "0.6"
```

### 步骤 2: 创建 lib.rs

`crates/scode-provider-openai/src/lib.rs`：

```rust
//! OpenAI LLM Provider for scode
//!
//! 实现 `Plugin` + `LlmProvider` trait，提供对 OpenAI Chat Completions API 的完整集成。
//! 组合 `OpenAiClient`（HTTP）、`OpenAiSseParser`（SSE 流式解析）、
//! `OpenAiToolConverter`（工具格式转换）三个模块。

pub mod client;
pub mod sse;
pub mod tool_convert;
pub mod types;
pub mod provider;

pub use provider::{OpenAiProvider, create_openai_provider, register_openai};
```

### 步骤 3: 实现 types.rs

定义 OpenAI API 请求/响应序列化结构体（见数据结构章节）。

### 步骤 4: 实现 client.rs

封装 HTTP 请求逻辑：

```rust
impl OpenAiClient {
    pub fn new(api_key: &str, base_url: Option<&str>) -> Self {
        Self {
            http: Client::new(),
            api_key: api_key.to_string(),
            base_url: base_url
                .unwrap_or("https://api.openai.com")
                .trim_end_matches('/')
                .to_string(),
        }
    }

    pub async fn send_chat_request(
        &self,
        request: &ChatCompletionRequest,
    ) -> Result<reqwest::Response> {
        let url = format!("{}/v1/chat/completions", self.base_url);
        let response = self.http
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .header("Content-Type", "application/json")
            .json(request)
            .send()
            .await
            .map_err(|e| ScodeError::NetworkError {
                message: format!("OpenAI request failed: {}", e),
                source: Some(Box::new(e)),
            })?;

        let status = response.status();
        if !status.is_success() {
            // 读取错误体用于诊断
            let body = response.text().await.unwrap_or_default();
            return Err(ScodeError::ProviderError {
                provider: "openai".to_string(),
                message: format!("HTTP {}: {}", status, body),
                source: None,
            });
        }

        Ok(response)
    }
}
```

### 步骤 5: 实现 sse.rs

SSE 解析核心逻辑：
- 按 `\n\n` 分割 SSE 事件
- 提取 `data: ` 后的内容
- `data: [DONE]` → 发出 `StreamEvent::Done`
- JSON 解析为 `ChatCompletionChunk`
- `delta.content` → `StreamEvent::TextDelta`
- `delta.tool_calls` 首次出现（有 id + name）→ `ToolCallStart`
- `delta.tool_calls` 后续（有 arguments 增量）→ `ToolCallDelta`
- `finish_reason == "tool_calls"` → 对每个活跃 tool call 发出 `ToolCallEnd`
- `usage` 字段 → `StreamEvent::Usage`

### 步骤 6: 实现 tool_convert.rs

转换逻辑：
- `ToolDefinition.input_schema` → `OpenAiFunction.parameters`
- `ToolDefinition.name` → `OpenAiFunction.name`
- `ToolDefinition.description` → `OpenAiFunction.description`
- 外层包装 `OpenAiTool { type: "function", function }`

### 步骤 7: 实现 provider.rs

组装所有模块，实现 Plugin + LlmProvider。

### 步骤 8: 修改 startup.rs

```rust
// crates/scode/src/startup.rs（新增分支）

for (name, provider_config) in &config.providers {
    match name.as_str() {
        "anthropic" => {
            register_anthropic(&mut registry, config)?;
        }
        "openai" => {
            register_openai(&mut registry, config)?;
        }
        _ => {
            tracing::warn!("Unknown provider type: {}", name);
        }
    }
}
```

## 测试策略

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::{Mock, MockServer, ResponseTemplate};
    use wiremock::matchers::{method, path, header};

    /// 辅助: 构造最小 ScodeConfig
    fn test_config(api_key: &str) -> ScodeConfig { /* ... */ }

    /// 辅助: 构造 SSE 流式响应体
    fn sse_response(chunks: &[&str]) -> String {
        chunks.iter()
            .map(|c| format!("data: {}\n\n", c))
            .collect::<String>()
            + "data: [DONE]\n\n"
    }

    // ── Plugin 生命周期 ──

    #[test]
    fn test_create_openai_provider() {
        let provider = create_openai_provider();
        assert_eq!(provider.metadata().name, "openai");
        assert_eq!(provider.metadata().plugin_type, PluginType::LlmProvider);
    }

    #[test]
    fn test_init_with_valid_config() {
        let mut provider = create_openai_provider();
        let config = test_config("sk-test-key");
        assert!(provider.init(&config).is_ok());
    }

    #[test]
    fn test_init_empty_api_key() {
        let mut provider = create_openai_provider();
        let config = test_config("");
        let err = provider.init(&config).unwrap_err();
        assert!(matches!(err, ScodeError::ConfigError { .. }));
    }

    #[test]
    fn test_init_missing_provider_config() {
        let mut provider = create_openai_provider();
        let config = ScodeConfig::default();  // 无 providers["openai"]
        let err = provider.init(&config).unwrap_err();
        assert!(matches!(err, ScodeError::ConfigError { .. }));
    }

    #[test]
    fn test_state_transitions() {
        let mut provider = create_openai_provider();
        let config = test_config("sk-test");
        provider.init(&config).unwrap();
        assert_eq!(provider.health(), HealthStatus::Degraded { .. });
        provider.start().unwrap();
        assert_eq!(provider.health(), HealthStatus::Healthy);
        provider.stop().unwrap();
    }

    // ── LlmProvider ──

    #[tokio::test]
    async fn test_models_returns_filtered_list() {
        let mut provider = create_openai_provider();
        // 配置只启用 gpt-4o
        let config = test_config_with_models("sk-test", vec!["gpt-4o"]);
        provider.init(&config).unwrap();
        provider.start().unwrap();
        let models = provider.models().await.unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "gpt-4o");
    }

    #[test]
    fn test_count_tokens() {
        let mut provider = create_openai_provider();
        let config = test_config("sk-test");
        provider.init(&config).unwrap();
        let count = provider.count_tokens("Hello, world!").unwrap();
        assert!(count > 0);
    }

    #[tokio::test]
    async fn test_chat_not_running() {
        let mut provider = create_openai_provider();
        let config = test_config("sk-test");
        provider.init(&config).unwrap();
        // 未调用 start()
        let result = provider.chat(&[], &ChatOptions::default()).await;
        assert!(result.is_err());
    }

    // ── SSE 解析 ──

    #[tokio::test]
    async fn test_chat_stream_text() {
        let mock_server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .and(header("Authorization", "Bearer sk-test"))
            .respond_with(ResponseTemplate::new(200)
                .set_body_raw(
                    sse_response(&[
                        r#"{"id":"x","choices":[{"delta":{"content":"Hello"},"finish_reason":null}]}"#,
                        r#"{"id":"x","choices":[{"delta":{"content":" world"},"finish_reason":"stop"}],"usage":{"prompt_tokens":10,"completion_tokens":2}}"#,
                    ]),
                    "text/event-stream",
                ))
            .mount(&mock_server)
            .await;

        // 使用 mock_server.uri() 作为 base_url
        // 验证 stream 产出: TextDelta("Hello"), TextDelta(" world"), Usage(...), Done
    }

    #[tokio::test]
    async fn test_chat_stream_tool_call() {
        // mock 响应包含 tool_calls delta
        // 验证 stream 产出: ToolCallStart, ToolCallDelta, ToolCallEnd, Done
    }

    // ── 工具转换 ──

    #[test]
    fn test_tool_definition_to_openai_format() {
        let tools = vec![ToolDefinition {
            name: "read_file".to_string(),
            description: "Read a file".to_string(),
            input_schema: serde_json::json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }),
        }];
        let openai_tools = OpenAiToolConverter::to_openai_tools(&tools);
        assert_eq!(openai_tools[0].tool_type, "function");
        assert_eq!(openai_tools[0].function.name, "read_file");
    }

    // ── 注册 ──

    #[test]
    fn test_register_openai_success() {
        let mut registry = PluginRegistry::new();
        let config = test_config("sk-test-key");
        assert!(register_openai(&mut registry, &config).is_ok());
    }

    #[test]
    fn test_register_openai_duplicate() {
        let mut registry = PluginRegistry::new();
        let config = test_config("sk-test-key");
        register_openai(&mut registry, &config).unwrap();
        let result = register_openai(&mut registry, &config);
        assert!(result.is_err());
    }

    #[test]
    fn test_register_openai_bad_config() {
        let mut registry = PluginRegistry::new();
        let config = test_config("");
        let result = register_openai(&mut registry, &config);
        assert!(result.is_err());
    }
}
```

## 验收标准

1. `cargo build -p scode-provider-openai` 编译成功
2. `cargo test -p scode-provider-openai` 全部通过
3. `create_openai_provider()` 返回有效的未初始化实例
4. `init()` 成功从 `config.providers["openai"]` 读取配置并创建客户端
5. `init()` 在 api_key 为空时返回 `ScodeError::ConfigError`
6. `init()` 在 provider 配置缺失时返回 `ScodeError::ConfigError`
7. `start()` / `stop()` 正确管理状态转换
8. `health()` 在各状态下返回正确的 `HealthStatus`
9. `models()` 返回配置过滤后的模型列表
10. `count_tokens()` 使用 `EstimateCounter` 返回合理的估算值
11. `chat()` 在未 Running 状态下返回 `ProviderError`
12. `chat()` 通过 mock server 验证完整的 SSE 流式响应（`data: [DONE]` 正确结束）
13. `chat()` 支持 tools 参数传递，function calling 请求/响应正确转换
14. `register_openai()` 成功注册到 `PluginRegistry`
15. `startup.rs` 在 `provider_type == "openai"` 时正确注册
16. 配置 OpenAI API key 后，`/model list` 可列出 `openai/gpt-4o`

## 边界与异常

| 场景 | 处理方式 |
|------|----------|
| `config.providers` 中无 "openai" 键 | `init` 返回 `ConfigError` |
| api_key 为空字符串 | `init` 返回 `ConfigError`，消息提示设置 `OPENAI_API_KEY` |
| api_key 含 `${ENV_VAR}` 占位符未替换 | 原样传递（替换在 spec 04 处理） |
| 配置的 models 列表含未知模型 ID | 警告日志 + 跳过，不报错 |
| 配置的 models 列表为空 | 使用全部内置模型 |
| 未 init 就调用 start | 返回 `PluginError` |
| 未 start 就调用 chat | 返回 `ProviderError` |
| stop 后再调用 chat | 返回 `ProviderError` |
| HTTP 请求超时/网络错误 | 通过 `RetryExecutor` 重试 |
| HTTP 401 响应 | `RetryExecutor` 判定不可重试，立即返回错误 |
| HTTP 429 响应（rate limit） | `RetryExecutor` 按退避策略重试 |
| HTTP 400 响应（参数错误） | 不重试，立即返回 `ProviderError` |
| SSE 流中途断开 | 发出 `StreamEvent::Error` |
| SSE `data:` 行非法 JSON | 返回 `ParseError` |
| `data: [DONE]` 后仍有数据 | 忽略后续数据 |
| 无效模型名 | API 返回 400/404，转为 `ProviderError` |
| 空消息列表 | 透传给 API，由 API 返回错误 |
| tools 列表为空 | 不发送 `tools` 和 `tool_choice` 字段 |
| function calling arguments 非法 JSON 字符串 | 返回 `ParseError` |
| count_tokens 空字符串 | 返回 0 |
| 重复注册同名 provider | `registry.register` 返回 `PluginError` |
| base_url 指向非 OpenAI 兼容端点 | 网络错误或解析错误，正常走重试/报错流程 |

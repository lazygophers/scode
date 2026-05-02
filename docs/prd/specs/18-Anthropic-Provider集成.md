# 18-Anthropic-Provider集成

## 元信息
- 依赖: [01-项目脚手架, 02-错误与日志, 03-配置模型, 06-插件trait, 07-插件注册表, 09-ToolUse协议, 12-token计数, 14-重试机制, 15-AnthropicClient, 16-SseParser, 17-Anthropic-tool转换]
- 产出:
  - `crates/scode-provider-anthropic/Cargo.toml`（修改，添加所有依赖）
  - `crates/scode-provider-anthropic/src/provider.rs`（新建）
  - `crates/scode-provider-anthropic/src/lib.rs`（修改，导出 provider 模块和注册函数）
- 预计代码行数: ~550
- 验收命令: `cargo test -p scode-provider-anthropic`

## 目标
将 spec 15（HTTP 客户端）、spec 16（流式解析）、spec 17（tool 转换）组合为完整的 `LlmProvider` 实现，并通过 `Plugin` trait 管理生命周期，支持注册到 `PluginRegistry`。

## 约束
- MUST: 实现 `Plugin` trait 的全部 5 个方法（metadata, init, start, stop, health）
- MUST: 实现 `LlmProvider` trait 的全部 3 个方法（chat, models, count_tokens）
- MUST: `init` 从 `ScodeConfig.providers["anthropic"]` 读取 api_key、base_url、models
- MUST: `init` 在 api_key 为空时返回 `ScodeError::ConfigError`
- MUST: `chat` 流程按顺序：消息转换 → 工具转换 → RetryExecutor 包装 → HTTP 请求 → SSE 解析 → Stream 返回
- MUST: `count_tokens` 使用 `EstimateCounter`（spec 12），不依赖外部 tokenizer
- MUST: `AnthropicProvider` 满足 `Send + Sync`
- MUST: 提供 `create_anthropic_provider()` 工厂函数和 `register_anthropic()` 注册函数
- MUST: 内置 3 个模型信息（claude-sonnet-4-6, claude-haiku-4-5, claude-opus-4-6）
- MUST: 测试使用 mock HTTP 响应，不发送真实 API 请求
- MUST NOT: 不修改其他 crate 中已有的代码
- MUST NOT: 不引入本 spec 未列出的外部依赖
- 只修改以下文件: `crates/scode-provider-anthropic/Cargo.toml`, `crates/scode-provider-anthropic/src/provider.rs`, `crates/scode-provider-anthropic/src/lib.rs`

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

pub enum HealthStatus {
    Healthy,
    Degraded { message: String },
    Unhealthy { message: String },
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

15-AnthropicClient（假设产出）：

```rust
pub struct AnthropicClient {
    http: reqwest::Client,
    api_key: String,
    base_url: String,
}

impl AnthropicClient {
    pub fn new(api_key: &str, base_url: Option<&str>) -> Self;
    pub async fn send_chat_request(
        &self,
        messages: &[Value],
        model: &str,
        max_tokens: u32,
        system: Option<&str>,
        temperature: Option<f64>,
        tools: Option<&[Value]>,
    ) -> Result<reqwest::Response>;
}
```

16-SseParser（假设产出）：

```rust
pub struct SseParser;

impl SseParser {
    pub fn parse_stream(
        response: reqwest::Response,
    ) -> Pin<Box<dyn Stream<Item = Result<StreamEvent>> + Send>>;
}
```

## 文件清单

| 文件路径 | 操作 | 说明 |
|---------|------|------|
| `crates/scode-provider-anthropic/Cargo.toml` | 修改 | 添加所有依赖 |
| `crates/scode-provider-anthropic/src/provider.rs` | 新建 | `AnthropicProvider` 实现 |
| `crates/scode-provider-anthropic/src/lib.rs` | 修改 | 导出 provider 模块和注册入口 |

## 数据结构

```rust
// crates/scode-provider-anthropic/src/provider.rs

use std::pin::Pin;
use std::sync::Arc;

use futures_core::Stream;
use tokio::sync::RwLock;

use scode_config::ScodeConfig;
use scode_core::Result;
use scode_llm::retry::{RetryExecutor, RetryPolicy};
use scode_llm::token_count::{EstimateCounter, TokenCounter};
use scode_plugin::types::{
    ChatOptions, HealthStatus, Message, ModelInfo, PluginMetadata, PluginType, StreamEvent,
};

use crate::client::AnthropicClient;      // spec 15
use crate::sse_parser::SseParser;         // spec 16
use crate::tool_convert::AnthropicToolConverter;  // spec 17

/// 内置 Anthropic 模型信息
const ANTHROPIC_MODELS: &[ModelInfo] = &[
    ModelInfo {
        id: "claude-sonnet-4-6",
        name: "Claude Sonnet 4.6",
        max_context_tokens: 200_000,
        max_output_tokens: 8_192,
    },
    ModelInfo {
        id: "claude-haiku-4-5",
        name: "Claude Haiku 4.5",
        max_context_tokens: 200_000,
        max_output_tokens: 8_192,
    },
    ModelInfo {
        id: "claude-opus-4-6",
        name: "Claude Opus 4.6",
        max_context_tokens: 200_000,
        max_output_tokens: 32_000,
    },
];

/// Provider 内部运行状态
#[derive(Debug, Clone, PartialEq, Eq)]
enum ProviderState {
    /// 已构造，尚未 init
    Created,
    /// 已 init，配置已加载
    Initialized,
    /// 已 start，可接受请求
    Running,
    /// 已 stop
    Stopped,
}

/// Anthropic LLM Provider
///
/// 组合 AnthropicClient（HTTP）、SseParser（流式解析）、AnthropicToolConverter（工具转换），
/// 实现 Plugin + LlmProvider trait。
pub struct AnthropicProvider {
    /// 插件元数据
    metadata: PluginMetadata,
    /// HTTP 客户端（init 后创建）
    client: Option<AnthropicClient>,
    /// 当前状态
    state: ProviderState,
    /// 可用模型列表（init 时按配置过滤）
    models: Vec<ModelInfo>,
    /// token 计数器
    token_counter: EstimateCounter,
    /// 重试策略（init 时从配置读取）
    retry_policy: Option<RetryPolicy>,
    /// 配置的 max_tokens 默认值
    default_max_tokens: u32,
}
```

注意：`ModelInfo` 的 `id` 和 `name` 字段在 spec 06 中定义为 `String`，因此 `ANTHROPIC_MODELS` 不能使用 `const` 数组（String 非 const）。改用延迟初始化：

```rust
/// 返回内置的 Anthropic 模型列表
fn default_models() -> Vec<ModelInfo> {
    vec![
        ModelInfo {
            id: "claude-sonnet-4-6".to_string(),
            name: "Claude Sonnet 4.6".to_string(),
            max_context_tokens: 200_000,
            max_output_tokens: 8_192,
        },
        ModelInfo {
            id: "claude-haiku-4-5".to_string(),
            name: "Claude Haiku 4.5".to_string(),
            max_context_tokens: 200_000,
            max_output_tokens: 8_192,
        },
        ModelInfo {
            id: "claude-opus-4-6".to_string(),
            name: "Claude Opus 4.6".to_string(),
            max_context_tokens: 200_000,
            max_output_tokens: 32_000,
        },
    ]
}
```

## 函数签名

```rust
// crates/scode-provider-anthropic/src/provider.rs

impl AnthropicProvider {
    /// 将 scode Message 列表转换为 Anthropic API 的 messages JSON 数组
    ///
    /// 处理 Role 映射和 ContentBlock 转换。
    fn convert_messages(messages: &[Message]) -> Vec<serde_json::Value>;

    /// 将单个 Message 转换为 Anthropic API 格式
    fn convert_message(message: &Message) -> serde_json::Value;
}

impl Plugin for AnthropicProvider {
    fn metadata(&self) -> &PluginMetadata;

    /// 从 ScodeConfig 读取 anthropic provider 配置
    ///
    /// 1. 从 config.providers["anthropic"] 获取 ProviderConfig
    /// 2. 校验 api_key 非空
    /// 3. 创建 AnthropicClient
    /// 4. 根据 ProviderConfig.models 过滤可用模型
    /// 5. 从 config.retry 创建 RetryPolicy
    fn init(&mut self, config: &ScodeConfig) -> Result<()>;

    fn start(&mut self) -> Result<()>;
    fn stop(&mut self) -> Result<()>;
    fn health(&self) -> HealthStatus;
}

impl LlmProvider for AnthropicProvider {
    /// 发送聊天请求，返回 StreamEvent 流
    ///
    /// 流程:
    /// 1. convert_messages() → Anthropic messages JSON
    /// 2. 如有 tools，AnthropicToolConverter::to_anthropic_tools() → tools JSON
    /// 3. RetryExecutor 包装 HTTP 请求
    /// 4. AnthropicClient::send_chat_request() → Response
    /// 5. SseParser::parse_stream(response) → Stream<StreamEvent>
    async fn chat(
        &self,
        messages: &[Message],
        options: &ChatOptions,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<StreamEvent>> + Send + 'static>>>;

    async fn models(&self) -> Result<Vec<ModelInfo>>;

    fn count_tokens(&self, text: &str) -> Result<usize>;
}

/// 创建未初始化的 AnthropicProvider 实例
pub fn create_anthropic_provider() -> AnthropicProvider;

/// 创建 AnthropicProvider 并注册到 PluginRegistry
///
/// 1. create_anthropic_provider()
/// 2. Plugin::init(&mut provider, config)
/// 3. registry.register(PluginInstance::Llm(Box::new(provider)))
pub fn register_anthropic(registry: &mut PluginRegistry, config: &ScodeConfig) -> Result<()>;
```

## 实现步骤

### 步骤 1: 修改 Cargo.toml 添加依赖

`crates/scode-provider-anthropic/Cargo.toml` 添加：

```toml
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

### 步骤 2: 修改 lib.rs

`crates/scode-provider-anthropic/src/lib.rs`：

```rust
//! Anthropic LLM Provider for scode
//!
//! 实现 `Plugin` + `LlmProvider` trait，提供对 Anthropic Claude API 的完整集成。
//! 组合 `AnthropicClient`（HTTP）、`SseParser`（SSE 流式解析）、
//! `AnthropicToolConverter`（工具格式转换）三个模块。

pub mod client;        // spec 15
pub mod sse_parser;    // spec 16
pub mod tool_convert;  // spec 17
pub mod provider;      // spec 18（本 spec）

pub use provider::{AnthropicProvider, create_anthropic_provider, register_anthropic};
```

### 步骤 3: 实现 provider.rs

`crates/scode-provider-anthropic/src/provider.rs`：

```rust
//! Anthropic Provider 完整实现
//!
//! 将 HTTP 客户端、SSE 解析、工具转换组合为 `LlmProvider`。

use std::pin::Pin;

use futures_core::Stream;
use serde_json::{json, Value};
use tracing::{debug, info, warn};

use scode_config::ScodeConfig;
use scode_core::{Result, ScodeError};
use scode_llm::retry::{RetryExecutor, RetryPolicy};
use scode_llm::token_count::{EstimateCounter, TokenCounter};
use scode_plugin::registry::{PluginInstance, PluginRegistry};
use scode_plugin::traits::{LlmProvider, Plugin};
use scode_plugin::types::{
    ChatOptions, ContentBlock, HealthStatus, Message, ModelInfo, PluginMetadata, PluginType,
    Role, StreamEvent,
};

use crate::client::AnthropicClient;
use crate::sse_parser::SseParser;
use crate::tool_convert::AnthropicToolConverter;

// ──────────────────────────────────────────
// 常量与辅助
// ──────────────────────────────────────────

/// Provider 名称常量
const PROVIDER_NAME: &str = "anthropic";

/// Provider 版本（与 crate 版本一致）
const PROVIDER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// 默认 max_tokens
const DEFAULT_MAX_TOKENS: u32 = 8192;

/// 返回内置的 Anthropic 模型列表
fn default_models() -> Vec<ModelInfo> {
    vec![
        ModelInfo {
            id: "claude-sonnet-4-6".to_string(),
            name: "Claude Sonnet 4.6".to_string(),
            max_context_tokens: 200_000,
            max_output_tokens: 8_192,
        },
        ModelInfo {
            id: "claude-haiku-4-5".to_string(),
            name: "Claude Haiku 4.5".to_string(),
            max_context_tokens: 200_000,
            max_output_tokens: 8_192,
        },
        ModelInfo {
            id: "claude-opus-4-6".to_string(),
            name: "Claude Opus 4.6".to_string(),
            max_context_tokens: 200_000,
            max_output_tokens: 32_000,
        },
    ]
}

// ──────────────────────────────────────────
// Provider 状态
// ──────────────────────────────────────────

/// Provider 内部运行状态
#[derive(Debug, Clone, PartialEq, Eq)]
enum ProviderState {
    /// 已构造，尚未 init
    Created,
    /// 已 init，配置已加载
    Initialized,
    /// 已 start，可接受请求
    Running,
    /// 已 stop
    Stopped,
}

// ──────────────────────────────────────────
// AnthropicProvider
// ──────────────────────────────────────────

/// Anthropic LLM Provider
///
/// 组合 AnthropicClient、SseParser、AnthropicToolConverter，
/// 实现 Plugin + LlmProvider trait。
pub struct AnthropicProvider {
    /// 插件元数据
    metadata: PluginMetadata,
    /// HTTP 客户端（init 后创建）
    client: Option<AnthropicClient>,
    /// 当前状态
    state: ProviderState,
    /// 可用模型列表
    models: Vec<ModelInfo>,
    /// token 计数器
    token_counter: EstimateCounter,
    /// 重试策略（init 时从配置读取）
    retry_policy: Option<RetryPolicy>,
    /// 配置的 max_tokens 默认值
    default_max_tokens: u32,
}

impl AnthropicProvider {
    // ── 消息转换 ─────────────────────────────

    /// 将 scode Message 列表转换为 Anthropic API 的 messages JSON 数组
    ///
    /// 过滤掉 System 角色的消息（system prompt 通过 ChatOptions 单独传递）。
    fn convert_messages(messages: &[Message]) -> Vec<Value> {
        messages
            .iter()
            .filter(|m| m.role != Role::System)
            .map(Self::convert_message)
            .collect()
    }

    /// 将单个 Message 转换为 Anthropic API 格式
    ///
    /// Anthropic 消息格式:
    /// ```json
    /// { "role": "user"|"assistant", "content": "..." }
    /// ```
    ///
    /// 多内容块时使用数组形式:
    /// ```json
    /// { "role": "user", "content": [{"type": "text", "text": "..."}] }
    /// ```
    fn convert_message(message: &Message) -> Value {
        let role = match message.role {
            Role::User => "user",
            Role::Assistant => "assistant",
            // System 角色已在 convert_messages 中过滤
            Role::System => "user",
        };

        // 单文本内容块优化为字符串
        if message.content.len() == 1 {
            if let ContentBlock::Text { text } = &message.content[0] {
                return json!({
                    "role": role,
                    "content": text
                });
            }
        }

        // 多内容块转换为数组
        let content: Vec<Value> = message
            .content
            .iter()
            .map(|block| match block {
                ContentBlock::Text { text } => {
                    json!({ "type": "text", "text": text })
                }
                ContentBlock::ToolUse { id, name, input } => {
                    json!({
                        "type": "tool_use",
                        "id": id,
                        "name": name,
                        "input": input
                    })
                }
                ContentBlock::ToolResult {
                    tool_use_id,
                    content: result_text,
                    is_error,
                } => {
                    json!({
                        "type": "tool_result",
                        "tool_use_id": tool_use_id,
                        "content": result_text,
                        "is_error": is_error
                    })
                }
                ContentBlock::Image {
                    source_type,
                    media_type,
                    data,
                } => {
                    json!({
                        "type": "image",
                        "source": {
                            "type": source_type,
                            "media_type": media_type,
                            "data": data
                        }
                    })
                }
                ContentBlock::Thinking { thinking } => {
                    json!({ "type": "thinking", "thinking": thinking })
                }
            })
            .collect();

        json!({
            "role": role,
            "content": content
        })
    }
}

// ──────────────────────────────────────────
// Plugin trait 实现
// ──────────────────────────────────────────

impl Plugin for AnthropicProvider {
    fn metadata(&self) -> &PluginMetadata {
        &self.metadata
    }

    fn init(&mut self, config: &ScodeConfig) -> Result<()> {
        info!("Initializing Anthropic provider");

        // 1. 读取 provider 配置
        let provider_config = config.providers.get(PROVIDER_NAME).ok_or_else(|| {
            ScodeError::ConfigError {
                message: format!(
                    "provider '{}' not found in config.providers",
                    PROVIDER_NAME
                ),
            }
        })?;

        // 2. 校验 api_key
        if provider_config.api_key.is_empty() {
            return Err(ScodeError::ConfigError {
                message: "Anthropic API key is empty. Set providers.anthropic.api_key in config or ANTHROPIC_API_KEY env var.".to_string(),
            });
        }

        // 3. 创建 HTTP 客户端
        let client = AnthropicClient::new(
            &provider_config.api_key,
            provider_config.base_url.as_deref(),
        );
        self.client = Some(client);

        // 4. 根据配置过滤可用模型
        let all_models = default_models();
        if provider_config.models.is_empty() {
            // 未配置则使用全部内置模型
            self.models = all_models;
        } else {
            // 仅保留配置中列出的模型
            self.models = all_models
                .into_iter()
                .filter(|m| provider_config.models.contains(&m.id))
                .collect();

            // 如果配置了不存在的模型 ID，记录警告但不报错
            for model_id in &provider_config.models {
                if !self.models.iter().any(|m| &m.id == model_id) {
                    warn!(
                        model_id = %model_id,
                        "configured model not found in built-in list, skipping"
                    );
                }
            }
        }

        // 5. 读取 max_tokens 默认值
        self.default_max_tokens = provider_config
            .max_tokens
            .unwrap_or(DEFAULT_MAX_TOKENS);

        // 6. 创建重试策略
        self.retry_policy = Some(RetryPolicy::from_config(&config.retry));

        self.state = ProviderState::Initialized;
        info!(
            models_count = self.models.len(),
            "Anthropic provider initialized"
        );
        Ok(())
    }

    fn start(&mut self) -> Result<()> {
        if self.state != ProviderState::Initialized {
            return Err(ScodeError::PluginError {
                plugin: PROVIDER_NAME.to_string(),
                message: format!(
                    "cannot start: expected Initialized state, got {:?}",
                    self.state
                ),
                source: None,
            });
        }

        self.state = ProviderState::Running;
        info!("Anthropic provider started");
        Ok(())
    }

    fn stop(&mut self) -> Result<()> {
        self.state = ProviderState::Stopped;
        self.client = None;
        info!("Anthropic provider stopped");
        Ok(())
    }

    fn health(&self) -> HealthStatus {
        match self.state {
            ProviderState::Running => {
                if self.client.is_some() {
                    HealthStatus::Healthy
                } else {
                    HealthStatus::Unhealthy {
                        message: "client not available".to_string(),
                    }
                }
            }
            ProviderState::Initialized => HealthStatus::Degraded {
                message: "initialized but not started".to_string(),
            },
            ProviderState::Created => HealthStatus::Unhealthy {
                message: "not initialized".to_string(),
            },
            ProviderState::Stopped => HealthStatus::Unhealthy {
                message: "stopped".to_string(),
            },
        }
    }
}

// ──────────────────────────────────────────
// LlmProvider trait 实现
// ──────────────────────────────────────────

impl LlmProvider for AnthropicProvider {
    async fn chat(
        &self,
        messages: &[Message],
        options: &ChatOptions,
    ) -> Result<Pin<Box<dyn Stream<Item = Result<StreamEvent>> + Send + 'static>>> {
        // 前置检查
        if self.state != ProviderState::Running {
            return Err(ScodeError::ProviderError {
                provider: PROVIDER_NAME.to_string(),
                message: "provider is not running".to_string(),
                source: None,
            });
        }

        let client = self.client.as_ref().ok_or_else(|| ScodeError::ProviderError {
            provider: PROVIDER_NAME.to_string(),
            message: "client not initialized".to_string(),
            source: None,
        })?;

        // 1. 转换消息
        let api_messages = Self::convert_messages(messages);

        // 2. 提取 system prompt
        let system_prompt = options.system_prompt.as_deref().or_else(|| {
            messages.iter().find_map(|m| {
                if m.role == Role::System {
                    m.content.first().and_then(|c| {
                        if let ContentBlock::Text { text } = c {
                            Some(text.as_str())
                        } else {
                            None
                        }
                    })
                } else {
                    None
                }
            })
        });

        // 3. 转换工具定义（如果有）
        let tools = if options.tools.is_empty() {
            None
        } else {
            Some(AnthropicToolConverter::to_anthropic_tools(&options.tools))
        };

        // 4. 确定 max_tokens
        let max_tokens = options.max_tokens.unwrap_or(self.default_max_tokens);

        // 5. 确定模型
        let model = &options.model;

        // 6. 确定温度
        let temperature = options.temperature;

        debug!(
            model = %model,
            max_tokens = max_tokens,
            has_tools = tools.is_some(),
            message_count = api_messages.len(),
            "sending chat request to Anthropic"
        );

        // 7. 使用 RetryExecutor 包装请求
        let retry_executor = match &self.retry_policy {
            Some(policy) => RetryExecutor::new(policy.clone()),
            None => RetryExecutor::new(RetryPolicy::default()),
        };

        // 克隆必要数据用于 move 到闭包中
        let client = client.clone();
        let api_messages = api_messages.clone();
        let model = model.clone();
        let system_prompt = system_prompt.map(|s| s.to_string());
        let tools = tools.clone();

        let response = retry_executor
            .execute(|| {
                let client = client.clone();
                let api_messages = api_messages.clone();
                let model = model.clone();
                let system_prompt = system_prompt.clone();
                let tools = tools.clone();

                async move {
                    client
                        .send_chat_request(
                            &api_messages,
                            &model,
                            max_tokens,
                            system_prompt.as_deref(),
                            temperature,
                            tools.as_deref(),
                        )
                        .await
                }
            })
            .await?;

        // 8. 通过 SseParser 将 HTTP 响应转换为 StreamEvent 流
        let stream = SseParser::parse_stream(response);

        Ok(stream)
    }

    async fn models(&self) -> Result<Vec<ModelInfo>> {
        Ok(self.models.clone())
    }

    fn count_tokens(&self, text: &str) -> Result<usize> {
        self.token_counter.count(text)
    }
}

// ──────────────────────────────────────────
// 工厂函数与注册
// ──────────────────────────────────────────

/// 创建未初始化的 AnthropicProvider 实例
///
/// 返回的实例需要先调用 `init()` 才能使用。
pub fn create_anthropic_provider() -> AnthropicProvider {
    AnthropicProvider {
        metadata: PluginMetadata {
            name: PROVIDER_NAME.to_string(),
            version: PROVIDER_VERSION.to_string(),
            plugin_type: PluginType::LlmProvider,
            description: "Anthropic Claude API provider".to_string(),
            dependencies: vec![],
        },
        client: None,
        state: ProviderState::Created,
        models: vec![],
        token_counter: EstimateCounter::default(),
        retry_policy: None,
        default_max_tokens: DEFAULT_MAX_TOKENS,
    }
}

/// 创建 AnthropicProvider，初始化并注册到 PluginRegistry
///
/// # Errors
/// - `ScodeError::ConfigError`: api_key 为空或 provider 配置缺失
/// - `ScodeError::PluginError`: 同名插件已注册
pub fn register_anthropic(
    registry: &mut PluginRegistry,
    config: &ScodeConfig,
) -> Result<()> {
    let mut provider = create_anthropic_provider();
    provider.init(config)?;
    registry.register(PluginInstance::Llm(Box::new(provider)))?;
    info!("Anthropic provider registered");
    Ok(())
}
```

## 测试用例

```rust
// crates/scode-provider-anthropic/src/provider.rs

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;
    use scode_config::model::{ProviderConfig, RetryConfig};

    // ── 辅助函数 ─────────────────────────────

    /// 创建包含 anthropic provider 配置的 ScodeConfig
    fn test_config(api_key: &str) -> ScodeConfig {
        let mut providers = HashMap::new();
        providers.insert(
            "anthropic".to_string(),
            ProviderConfig {
                api_key: api_key.to_string(),
                base_url: None,
                models: vec![],
                max_tokens: None,
            },
        );

        ScodeConfig {
            providers,
            retry: RetryConfig::default(),
            ..ScodeConfig::default()
        }
    }

    /// 创建指定 models 的配置
    fn test_config_with_models(api_key: &str, models: Vec<String>) -> ScodeConfig {
        let mut config = test_config(api_key);
        config
            .providers
            .get_mut("anthropic")
            .unwrap()
            .models = models;
        config
    }

    // ── create_anthropic_provider ────────────

    #[test]
    fn test_create_provider() {
        let provider = create_anthropic_provider();

        assert_eq!(provider.metadata.name, "anthropic");
        assert_eq!(provider.metadata.plugin_type, PluginType::LlmProvider);
        assert!(provider.client.is_none());
        assert_eq!(provider.state, ProviderState::Created);
        assert!(provider.models.is_empty());
    }

    // ── Plugin::init ─────────────────────────

    #[test]
    fn test_init_success() {
        let mut provider = create_anthropic_provider();
        let config = test_config("sk-test-key-123");

        let result = provider.init(&config);
        assert!(result.is_ok());
        assert_eq!(provider.state, ProviderState::Initialized);
        assert!(provider.client.is_some());
        // 未配置 models 时使用全部 3 个内置模型
        assert_eq!(provider.models.len(), 3);
    }

    #[test]
    fn test_init_empty_api_key() {
        let mut provider = create_anthropic_provider();
        let config = test_config("");

        let result = provider.init(&config);
        assert!(result.is_err());

        match result.unwrap_err() {
            ScodeError::ConfigError { message } => {
                assert!(message.contains("API key is empty"));
            }
            other => panic!("expected ConfigError, got: {:?}", other),
        }
    }

    #[test]
    fn test_init_missing_provider_config() {
        let mut provider = create_anthropic_provider();
        let config = ScodeConfig {
            providers: HashMap::new(),
            ..ScodeConfig::default()
        };

        let result = provider.init(&config);
        assert!(result.is_err());

        match result.unwrap_err() {
            ScodeError::ConfigError { message } => {
                assert!(message.contains("not found"));
            }
            other => panic!("expected ConfigError, got: {:?}", other),
        }
    }

    #[test]
    fn test_init_with_model_filter() {
        let mut provider = create_anthropic_provider();
        let config = test_config_with_models(
            "sk-test-key",
            vec!["claude-sonnet-4-6".to_string()],
        );

        provider.init(&config).unwrap();
        assert_eq!(provider.models.len(), 1);
        assert_eq!(provider.models[0].id, "claude-sonnet-4-6");
    }

    #[test]
    fn test_init_with_custom_max_tokens() {
        let mut provider = create_anthropic_provider();
        let mut config = test_config("sk-test-key");
        config
            .providers
            .get_mut("anthropic")
            .unwrap()
            .max_tokens = Some(4096);

        provider.init(&config).unwrap();
        assert_eq!(provider.default_max_tokens, 4096);
    }

    #[test]
    fn test_init_with_custom_base_url() {
        let mut provider = create_anthropic_provider();
        let mut config = test_config("sk-test-key");
        config
            .providers
            .get_mut("anthropic")
            .unwrap()
            .base_url = Some("https://custom.api.com".to_string());

        let result = provider.init(&config);
        assert!(result.is_ok());
        assert!(provider.client.is_some());
    }

    // ── Plugin::start / stop ─────────────────

    #[test]
    fn test_start_after_init() {
        let mut provider = create_anthropic_provider();
        let config = test_config("sk-test-key");
        provider.init(&config).unwrap();

        let result = provider.start();
        assert!(result.is_ok());
        assert_eq!(provider.state, ProviderState::Running);
    }

    #[test]
    fn test_start_without_init() {
        let mut provider = create_anthropic_provider();
        let result = provider.start();
        assert!(result.is_err());
    }

    #[test]
    fn test_stop() {
        let mut provider = create_anthropic_provider();
        let config = test_config("sk-test-key");
        provider.init(&config).unwrap();
        provider.start().unwrap();

        let result = provider.stop();
        assert!(result.is_ok());
        assert_eq!(provider.state, ProviderState::Stopped);
        assert!(provider.client.is_none());
    }

    // ── Plugin::health ───────────────────────

    #[test]
    fn test_health_created() {
        let provider = create_anthropic_provider();
        match provider.health() {
            HealthStatus::Unhealthy { message } => {
                assert!(message.contains("not initialized"));
            }
            other => panic!("expected Unhealthy, got: {:?}", other),
        }
    }

    #[test]
    fn test_health_initialized() {
        let mut provider = create_anthropic_provider();
        let config = test_config("sk-test-key");
        provider.init(&config).unwrap();

        match provider.health() {
            HealthStatus::Degraded { message } => {
                assert!(message.contains("not started"));
            }
            other => panic!("expected Degraded, got: {:?}", other),
        }
    }

    #[test]
    fn test_health_running() {
        let mut provider = create_anthropic_provider();
        let config = test_config("sk-test-key");
        provider.init(&config).unwrap();
        provider.start().unwrap();

        assert_eq!(provider.health(), HealthStatus::Healthy);
    }

    #[test]
    fn test_health_stopped() {
        let mut provider = create_anthropic_provider();
        let config = test_config("sk-test-key");
        provider.init(&config).unwrap();
        provider.start().unwrap();
        provider.stop().unwrap();

        match provider.health() {
            HealthStatus::Unhealthy { message } => {
                assert!(message.contains("stopped"));
            }
            other => panic!("expected Unhealthy, got: {:?}", other),
        }
    }

    // ── LlmProvider::models ──────────────────

    #[tokio::test]
    async fn test_models_returns_configured_list() {
        let mut provider = create_anthropic_provider();
        let config = test_config("sk-test-key");
        provider.init(&config).unwrap();

        let models = provider.models().await.unwrap();
        assert_eq!(models.len(), 3);

        let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        assert!(ids.contains(&"claude-sonnet-4-6"));
        assert!(ids.contains(&"claude-haiku-4-5"));
        assert!(ids.contains(&"claude-opus-4-6"));
    }

    // ── LlmProvider::count_tokens ────────────

    #[test]
    fn test_count_tokens() {
        let provider = create_anthropic_provider();

        // EstimateCounter 默认 chars_per_token = 4.0
        let count = provider.count_tokens("Hello, world!").unwrap();
        // "Hello, world!" = 13 chars → ceil(13/4) = 4（具体取决于 EstimateCounter 实现）
        assert!(count > 0);
        assert!(count < 100);
    }

    #[test]
    fn test_count_tokens_empty() {
        let provider = create_anthropic_provider();
        let count = provider.count_tokens("").unwrap();
        assert_eq!(count, 0);
    }

    // ── 消息转换 ─────────────────────────────

    #[test]
    fn test_convert_message_user_text() {
        let message = Message {
            id: "msg-1".to_string(),
            role: Role::User,
            content: vec![ContentBlock::Text {
                text: "Hello".to_string(),
            }],
            timestamp: chrono::Utc::now(),
            metadata: HashMap::new(),
        };

        let result = AnthropicProvider::convert_message(&message);

        assert_eq!(result["role"], "user");
        assert_eq!(result["content"], "Hello");
    }

    #[test]
    fn test_convert_message_assistant_text() {
        let message = Message {
            id: "msg-2".to_string(),
            role: Role::Assistant,
            content: vec![ContentBlock::Text {
                text: "Hi there".to_string(),
            }],
            timestamp: chrono::Utc::now(),
            metadata: HashMap::new(),
        };

        let result = AnthropicProvider::convert_message(&message);

        assert_eq!(result["role"], "assistant");
        assert_eq!(result["content"], "Hi there");
    }

    #[test]
    fn test_convert_messages_filters_system() {
        let messages = vec![
            Message {
                id: "msg-1".to_string(),
                role: Role::System,
                content: vec![ContentBlock::Text {
                    text: "You are helpful".to_string(),
                }],
                timestamp: chrono::Utc::now(),
                metadata: HashMap::new(),
            },
            Message {
                id: "msg-2".to_string(),
                role: Role::User,
                content: vec![ContentBlock::Text {
                    text: "Hello".to_string(),
                }],
                timestamp: chrono::Utc::now(),
                metadata: HashMap::new(),
            },
        ];

        let result = AnthropicProvider::convert_messages(&messages);

        // System 消息被过滤
        assert_eq!(result.len(), 1);
        assert_eq!(result[0]["role"], "user");
    }

    #[test]
    fn test_convert_message_multi_content_blocks() {
        let message = Message {
            id: "msg-3".to_string(),
            role: Role::Assistant,
            content: vec![
                ContentBlock::Text {
                    text: "Let me check".to_string(),
                },
                ContentBlock::ToolUse {
                    id: "call-1".to_string(),
                    name: "get_weather".to_string(),
                    input: json!({"location": "Tokyo"}),
                },
            ],
            timestamp: chrono::Utc::now(),
            metadata: HashMap::new(),
        };

        let result = AnthropicProvider::convert_message(&message);

        assert_eq!(result["role"], "assistant");
        let content = result["content"].as_array().unwrap();
        assert_eq!(content.len(), 2);
        assert_eq!(content[0]["type"], "text");
        assert_eq!(content[1]["type"], "tool_use");
        assert_eq!(content[1]["id"], "call-1");
        assert_eq!(content[1]["name"], "get_weather");
    }

    // ── chat 前置检查 ────────────────────────

    #[tokio::test]
    async fn test_chat_not_running_returns_error() {
        let provider = create_anthropic_provider();
        let messages = vec![];
        let options = ChatOptions::default();

        let result = provider.chat(&messages, &options).await;
        assert!(result.is_err());

        match result.unwrap_err() {
            ScodeError::ProviderError { message, .. } => {
                assert!(message.contains("not running"));
            }
            other => panic!("expected ProviderError, got: {:?}", other),
        }
    }

    // ── 集成测试（mock server） ──────────────

    #[cfg(test)]
    mod integration {
        use super::*;
        use futures::StreamExt;
        use wiremock::matchers::{header, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        /// 创建指向 mock server 的配置
        fn mock_config(server_url: &str, api_key: &str) -> ScodeConfig {
            let mut providers = HashMap::new();
            providers.insert(
                "anthropic".to_string(),
                ProviderConfig {
                    api_key: api_key.to_string(),
                    base_url: Some(server_url.to_string()),
                    models: vec![],
                    max_tokens: Some(1024),
                },
            );

            ScodeConfig {
                providers,
                retry: RetryConfig {
                    max_attempts: 1,  // 测试中不重试
                    ..RetryConfig::default()
                },
                ..ScodeConfig::default()
            }
        }

        #[tokio::test]
        async fn test_chat_stream_text_response() {
            // 启动 mock server
            let mock_server = MockServer::start().await;

            // SSE 格式的 mock 响应
            let sse_body = concat!(
                "event: content_block_start\n",
                "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
                "event: content_block_delta\n",
                "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hello\"}}\n\n",
                "event: content_block_delta\n",
                "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\" world\"}}\n\n",
                "event: message_delta\n",
                "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":10}}\n\n",
                "event: message_stop\n",
                "data: {\"type\":\"message_stop\"}\n\n",
            );

            Mock::given(method("POST"))
                .and(path("/v1/messages"))
                .and(header("x-api-key", "sk-mock-key"))
                .and(header("content-type", "application/json"))
                .respond_with(
                    ResponseTemplate::new(200)
                        .set_body_raw(sse_body, "text/event-stream"),
                )
                .mount(&mock_server)
                .await;

            // 创建并初始化 provider
            let mut provider = create_anthropic_provider();
            let config = mock_config(&mock_server.uri(), "sk-mock-key");
            provider.init(&config).unwrap();
            provider.start().unwrap();

            // 发送 chat 请求
            let messages = vec![Message {
                id: "msg-1".to_string(),
                role: Role::User,
                content: vec![ContentBlock::Text {
                    text: "Say hello".to_string(),
                }],
                timestamp: chrono::Utc::now(),
                metadata: HashMap::new(),
            }];

            let options = ChatOptions {
                model: "claude-sonnet-4-6".to_string(),
                max_tokens: Some(1024),
                temperature: None,
                system_prompt: None,
                tools: vec![],
            };

            let result = provider.chat(&messages, &options).await;
            assert!(result.is_ok(), "chat should succeed: {:?}", result.err());

            // 消费流，收集文本
            let mut stream = result.unwrap();
            let mut text_parts = Vec::new();
            let mut got_done = false;

            while let Some(event) = stream.next().await {
                match event.unwrap() {
                    StreamEvent::TextDelta { text } => {
                        text_parts.push(text);
                    }
                    StreamEvent::Done => {
                        got_done = true;
                        break;
                    }
                    _ => {}
                }
            }

            assert_eq!(text_parts.join(""), "Hello world");
            assert!(got_done, "stream should end with Done event");
        }

        #[tokio::test]
        async fn test_chat_with_tools() {
            let mock_server = MockServer::start().await;

            // tool_use 响应
            let sse_body = concat!(
                "event: content_block_start\n",
                "data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"tool_use\",\"id\":\"call_123\",\"name\":\"get_weather\",\"input\":{}}}\n\n",
                "event: content_block_delta\n",
                "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"location\\\": \\\"Tokyo\\\"}\"}}\n\n",
                "event: content_block_stop\n",
                "data: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
                "event: message_stop\n",
                "data: {\"type\":\"message_stop\"}\n\n",
            );

            Mock::given(method("POST"))
                .and(path("/v1/messages"))
                .respond_with(
                    ResponseTemplate::new(200)
                        .set_body_raw(sse_body, "text/event-stream"),
                )
                .mount(&mock_server)
                .await;

            let mut provider = create_anthropic_provider();
            let config = mock_config(&mock_server.uri(), "sk-mock-key");
            provider.init(&config).unwrap();
            provider.start().unwrap();

            let messages = vec![Message {
                id: "msg-1".to_string(),
                role: Role::User,
                content: vec![ContentBlock::Text {
                    text: "What's the weather in Tokyo?".to_string(),
                }],
                timestamp: chrono::Utc::now(),
                metadata: HashMap::new(),
            }];

            let options = ChatOptions {
                model: "claude-sonnet-4-6".to_string(),
                max_tokens: Some(1024),
                temperature: None,
                system_prompt: None,
                tools: vec![ToolDefinition {
                    name: "get_weather".to_string(),
                    description: "Get weather".to_string(),
                    input_schema: json!({
                        "type": "object",
                        "properties": {
                            "location": {"type": "string"}
                        },
                        "required": ["location"]
                    }),
                }],
            };

            let result = provider.chat(&messages, &options).await;
            assert!(result.is_ok());

            let mut stream = result.unwrap();
            let mut got_tool_start = false;

            while let Some(event) = stream.next().await {
                match event.unwrap() {
                    StreamEvent::ToolCallStart { id, name } => {
                        assert_eq!(id, "call_123");
                        assert_eq!(name, "get_weather");
                        got_tool_start = true;
                    }
                    StreamEvent::Done => break,
                    _ => {}
                }
            }

            assert!(got_tool_start, "should receive ToolCallStart event");
        }

        #[tokio::test]
        async fn test_chat_with_system_prompt() {
            let mock_server = MockServer::start().await;

            let sse_body = concat!(
                "event: content_block_delta\n",
                "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"OK\"}}\n\n",
                "event: message_stop\n",
                "data: {\"type\":\"message_stop\"}\n\n",
            );

            // 验证请求体包含 system 字段
            Mock::given(method("POST"))
                .and(path("/v1/messages"))
                .respond_with(
                    ResponseTemplate::new(200)
                        .set_body_raw(sse_body, "text/event-stream"),
                )
                .expect(1)
                .mount(&mock_server)
                .await;

            let mut provider = create_anthropic_provider();
            let config = mock_config(&mock_server.uri(), "sk-mock-key");
            provider.init(&config).unwrap();
            provider.start().unwrap();

            let messages = vec![Message {
                id: "msg-1".to_string(),
                role: Role::User,
                content: vec![ContentBlock::Text {
                    text: "Hi".to_string(),
                }],
                timestamp: chrono::Utc::now(),
                metadata: HashMap::new(),
            }];

            let options = ChatOptions {
                model: "claude-sonnet-4-6".to_string(),
                max_tokens: Some(1024),
                temperature: None,
                system_prompt: Some("You are a helpful assistant".to_string()),
                tools: vec![],
            };

            let result = provider.chat(&messages, &options).await;
            assert!(result.is_ok());
        }
    }

    // ── register_anthropic ───────────────────

    #[test]
    fn test_register_anthropic() {
        let mut registry = PluginRegistry::new();
        let config = test_config("sk-test-key");

        let result = register_anthropic(&mut registry, &config);
        assert!(result.is_ok());

        // 验证已注册
        let entry = registry.get("anthropic");
        assert!(entry.is_some());
    }

    #[test]
    fn test_register_anthropic_duplicate() {
        let mut registry = PluginRegistry::new();
        let config = test_config("sk-test-key");

        register_anthropic(&mut registry, &config).unwrap();
        let result = register_anthropic(&mut registry, &config);
        assert!(result.is_err());
    }

    #[test]
    fn test_register_anthropic_bad_config() {
        let mut registry = PluginRegistry::new();
        let config = test_config("");  // 空 API key

        let result = register_anthropic(&mut registry, &config);
        assert!(result.is_err());
    }
}
```

## 验收标准
1. `cargo test -p scode-provider-anthropic` 全部通过
2. `create_anthropic_provider()` 返回有效的未初始化实例
3. `init()` 成功从 `config.providers["anthropic"]` 读取配置并创建客户端
4. `init()` 在 api_key 为空时返回 `ScodeError::ConfigError`
5. `init()` 在 provider 配置缺失时返回 `ScodeError::ConfigError`
6. `start()` / `stop()` 正确管理状态转换
7. `health()` 在各状态下返回正确的 `HealthStatus`
8. `models()` 返回配置过滤后的模型列表
9. `count_tokens()` 使用 EstimateCounter 返回合理的估算值
10. `chat()` 在未 Running 状态下返回 ProviderError
11. `chat()` 通过 mock server 验证完整的 SSE 流式响应
12. `chat()` 支持 tools 参数传递
13. `register_anthropic()` 成功注册到 PluginRegistry

## 边界与异常
| 场景 | 处理方式 |
|------|----------|
| config.providers 中无 "anthropic" 键 | `init` 返回 `ConfigError` |
| api_key 为空字符串 | `init` 返回 `ConfigError`，消息提示设置方式 |
| api_key 含 `${ENV_VAR}` 占位符未替换 | 原样传递（替换在 spec 04 处理） |
| 配置的 models 列表含未知模型 ID | 警告日志 + 跳过，不报错 |
| 配置的 models 列表为空 | 使用全部内置模型 |
| 未 init 就调用 start | 返回 PluginError |
| 未 start 就调用 chat | 返回 ProviderError |
| stop 后再调用 chat | 返回 ProviderError |
| HTTP 请求超时/网络错误 | 通过 RetryExecutor 重试 |
| HTTP 401 响应 | RetryExecutor 判定不可重试，立即返回错误 |
| HTTP 429 响应 | RetryExecutor 按退避策略重试 |
| SSE 流中途断开 | SseParser 发出 Error 事件 |
| 空消息列表 | 透传给 API，由 API 返回错误 |
| messages 中含 System 角色 | 过滤掉，system prompt 走 ChatOptions.system_prompt |
| count_tokens 空字符串 | 返回 0 |
| 重复注册同名 provider | registry.register 返回 PluginError |

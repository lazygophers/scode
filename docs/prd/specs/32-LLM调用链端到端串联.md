# 32-LLM调用链端到端串联

## 元信息
- 依赖: [07-插件注册表, 11-上下文组装, 13-滑动窗口, 18-Anthropic-Provider集成, 30-主程序入口与启动流程]
- 产出:
  - `crates/scode-plugin/src/registry.rs`（修改，修复 boxed 方法）
  - `crates/scode/src/conversation_loop.rs`（修改，实现完整 LLM 调用链）
- 预计代码行数: ~200（修改）
- 验收命令: `cargo build -p scode && cargo test -p scode-plugin`

## 目标

修复 `LlmProviderPlugin::chat_boxed()` / `models_boxed()` 和 `ToolProviderPlugin::execute_boxed()` 的 RPITIT 生命周期问题，打通 `conversation_loop.rs` 中的完整 LLM 调用链，使 scode 能与实际 LLM API 进行流式对话。

## 背景：当前问题

`LlmProvider` trait 使用 RPITIT（Return Position Impl Trait In Trait）:

```rust
trait LlmProvider: Plugin {
    fn chat(&self, messages: &[Message], options: &ChatOptions)
        -> impl Future<Output = Result<Pin<Box<dyn Stream<...>>>>> + Send;
}
```

为了实现 object safety（注册表需要 `dyn` trait），定义了 `LlmProviderPlugin` wrapper trait 和自动 blanket impl:

```rust
trait LlmProviderPlugin: Plugin {
    fn chat_boxed(&self, ...) -> ChatBoxedFuture;
}

impl<T: LlmProvider> LlmProviderPlugin for T {
    fn chat_boxed(&self, ...) -> ChatBoxedFuture {
        // 问题: RPITIT 的生命周期无法满足 'static 要求
        // 当前: 返回 NotImplemented 错误
    }
}
```

`conversation_loop.rs` 因此无法通过 `PluginRegistry` 调用实际的 LLM provider，只返回 mock 回复。

## 约束

- MUST: 修复 `chat_boxed` 使其能正确代理 `LlmProvider::chat` 调用
- MUST: 修复 `models_boxed` ��其能正确代理 `LlmProvider::models` 调用
- MUST: 修复 `execute_boxed` 使其能正确代理 `ToolProvider::execute` 调用
- MUST: `conversation_loop::handle_chat_message()` 实现完整链路:
  1. 从 `PluginRegistry` 获取当前活跃的 LLM provider
  2. `ContextAssembler` 组装 system prompt + agent.md + 对话历史 + 用户消息
  3. `SlidingWindowStrategy` 裁剪超限上下文
  4. 调用 `provider.chat_boxed()` 发送请求
  5. 消费 `Stream<StreamEvent>` 流式事件
  6. 更新 `message_flow`（用户消息 + 助手流式回复）
- MUST: 实现 `CommandResult::ClearScreen` 分支（清空 message_flow）
- MUST: 实现 4 处 message_flow 更新（命令结果显示）
- MUST NOT: 修改 `LlmProvider` / `ToolProvider` trait 签名
- 只修改以下文件: `crates/scode-plugin/src/registry.rs`, `crates/scode/src/conversation_loop.rs`

## 技术方案

### 方案 A: Arc<Self> 包装（推荐）

修改 blanket impl，将 `&self` 克隆为 `Arc<Self>` 并 move 进 async block:

```rust
impl<T: LlmProvider + Clone + 'static> LlmProviderPlugin for T {
    fn chat_boxed(
        &self,
        messages: Vec<Message>,
        options: ChatOptions,
    ) -> ChatBoxedFuture {
        let this = self.clone();
        Box::pin(async move {
            this.chat(&messages, &options).await
        })
    }
}
```

要求: `AnthropicProvider` 实现 `Clone`（内部 `AnthropicClient` 含 `reqwest::Client` 已是 `Clone`）。

### 方案 B: PluginInstance 枚举匹配

在 `PluginRegistry` 中通过 `PluginInstance` 枚举的 match arm 直接调用具体类型:

```rust
pub async fn chat_with_active_provider(
    &self,
    messages: &[Message],
    options: &ChatOptions,
) -> Result<LlmStream> {
    match &self.active_llm {
        PluginInstance::Llm(provider) => provider.chat(messages, options).await,
        _ => Err(ScodeError::PluginError { ... }),
    }
}
```

### 方案 C: downcast 获取具体类型

使用 `Any::downcast_ref::<AnthropicProvider>()` 获取具体类型后调用 `chat()`。

**推荐方案 A**，因为它保持了 trait 的通用性，不绑定具体类型。

## conversation_loop 实现流程

```
handle_chat_message(input, app_state)
│
├─ 1. 添加用户消息到 conversation + message_flow
│
├─ 2. 组装上下文
│     ContextAssembler::new()
│       .with_base_prompt(base_prompt)
│       .with_agent_md(agent_md_content)
│       .assemble(&conversation, &token_counter)
│
├─ 3. 滑动窗口裁剪
│     SlidingWindowStrategy::truncate(&assembled, max_tokens)
│
├─ 4. 获取 provider 并调用 chat
│     let provider = registry.get_llm_provider(provider_name)?;
│     let stream = provider.chat_boxed(messages, options).await?;
│
├─ 5. 消费 stream
│     while let Some(event) = stream.next().await {
│       match event {
│         StreamEvent::Delta(text) → append to message_flow
│         StreamEvent::ToolCall(call) → 查找 tool → execute → 回传
│         StreamEvent::Done → finalize message
│         StreamEvent::Error(e) → display error
│       }
│     }
│
└─ 6. 添加助手完整消息到 conversation
```

## 验收标准

1. `cargo build -p scode` 编译成功
2. `cargo test -p scode-plugin` 全部通过（包括 registry 相关测试）
3. `cargo run` 启动后输入文字，能收到 Anthropic API 的实际流式回复
4. 对话历史在多轮对话中正确累积
5. `/clear` 命令清空消息流后可重新对话
6. 命令执行结果（如 `/help`）正确显示在消息流中
7. LLM 请求失败时自���重试（通过 RetryExecutor）

## 边界与异常

| 场景 | 处理 | 预期 |
|------|------|------|
| 无可用 LLM provider | 显示错误消息 | "No LLM provider available" |
| API key 为空 | provider init 失败 | warn 日志，对话时提示配置 |
| 网络超时 | RetryExecutor 自动重试 | 最多重试 max_attempts 次 |
| 流式响应中断 | 保留已接收内容 | 显示部分回复 + 错误提示 |
| 用户取消（Ctrl+C） | 取消 stream 消费 | 停止生成，保留已有内容 |
| token 超限 | 滑动窗口裁剪 | 自动移除旧消息 |

## 实现备注

- 此 spec 是 Phase 0.1 的补丁任务，修复已标记完成但实际未串通的核心链路
- 修复后 scode 才真正达到 "能对话" 的 MVP 状态
- 方案选择需考虑对后续 OpenAI Provider（#34）的兼容性

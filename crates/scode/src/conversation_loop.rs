// crates/scode/src/conversation_loop.rs

use scode_cmd::types::{CommandContext, CommandResult};
use scode_core::Result;
use scode_plugin::types::Message;

use crate::startup::RuntimeState;

/// 处理单轮用户输入。
///
/// 判断输入是 slash 命令还是普通消息，分别路由。
#[allow(dead_code)]
pub async fn handle_user_input(
    input: &str,
    state: &mut RuntimeState,
) -> Result<()> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Ok(());
    }

    // ── slash 命令检测
    if trimmed.starts_with('/') {
        return handle_slash_command(trimmed, state);
    }

    // ── 普通消息：走 LLM 调用链（TODO: 实现）
    handle_chat_message(trimmed, state).await
}

/// 处理 slash 命令。
#[allow(dead_code)]
fn handle_slash_command(input: &str, state: &mut RuntimeState) -> Result<()> {
    let mut ctx = CommandContext {
        config: &state.config,
        bus: &state.bus,
    };

    match state.command_registry.execute(input, &mut ctx) {
        Ok(result) => {
            match result {
                CommandResult::Message(msg) => {
                    let message = Message::system(&msg);
                    state.conversation.add_message(message);
                    // TODO: 更新 message_flow - 需要 renderer
                }
                CommandResult::Messages(msgs) => {
                    for msg in msgs {
                        let message = Message::system(&msg);
                        state.conversation.add_message(message);
                    }
                    // TODO: 更新 message_flow
                }
                CommandResult::ClearScreen => {
                    // TODO: 实现 TUI 清屏
                }
                CommandResult::SwitchMode(mode) => {
                    state.app.switch_mode(mode);
                }
                CommandResult::UpdateConfig(new_config) => {
                    state.config = *new_config;
                }
                CommandResult::Exit => {
                    state.app.quit();
                }
                CommandResult::None => {}
            }
            Ok(())
        }
        Err(e) => {
            let error_msg = format!("命令执行失败: {}", e);
            let message = Message::system(&error_msg);
            state.conversation.add_message(message);
            // TODO: 更新 message_flow
            Ok(())
        }
    }
}

/// 处理普通聊天消息：走 LLM 调用链。
#[allow(dead_code)]
async fn handle_chat_message(input: &str, state: &mut RuntimeState) -> Result<()> {
    // 添加用户消息到对话历史
    let user_message = Message::user(input);
    state.conversation.add_message(user_message.clone());

    // 更新消息流显示用户消息
    // TODO: 更新 message_flow

    // NOTE: LLM 调用链暂时简化，原因：
    // 1. PluginRegistry::get_llm_provider() 返回 &dyn LlmProviderPlugin
    // 2. LlmProviderPlugin::chat_boxed() 的自动实现返回 NotImplemented
    // 3. LlmProviderPlugin 不继承 LlmProvider，无法直接调用 chat()
    //
    // 解决方案选项：
    // - 选项 A: 修复插件架构，使 LlmProviderPlugin 正确代理 LlmProvider::chat
    // - 选项 B: 添加 PluginRegistry::get_llm_provider_raw() 返回 &dyn LlmProvider
    // - 选项 C: 使用 downcast 获取具体类型（如 AnthropicProvider）
    //
    // 当前返回模拟回复以完成主流程验证
    let mock_response = format!("（LLM 响应功能待实现）\n\n收到消息: {}", input);
    let assistant_message = Message::assistant(&mock_response);
    state.conversation.add_message(assistant_message);

    // TODO: 实现完整的 LLM 调用链
    // - 获取 LLM provider
    // - 组装上下文（ContextAssembler）
    // - 滑动窗口裁剪（SlidingWindowStrategy）
    // - 执行 LLM 调用（带重试）
    // - 消费流式响应（StreamEvent）
    // - 更新 message_flow

    // TODO: 更新消息流完成
    Ok(())
}

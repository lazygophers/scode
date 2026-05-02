//! 上下文组装器
//!
//! 将 base system prompt、agent.md 内容、额外系统指令片段
//! 与对话历史组装为发送给 LLM 的完整消息序列。

use crate::types::{Conversation, Message, Role};

pub type Result<T> = std::result::Result<T, scode_core::ScodeError>;

// ─── Token 计数 ───────────────────────────────

/// 每条消息的固定开销 token 数（role 标记、消息分隔符等）
pub const MESSAGE_OVERHEAD_TOKENS: usize = 4;

/// 工具调用或工具结果的固定开销 token 数（函数调用结构等）
pub const TOOL_CALL_OVERHEAD_TOKENS: usize = 10;

/// 图片内容的固定估算 token 数
pub const IMAGE_ESTIMATE_TOKENS: usize = 1000;

/// Token 计数 trait，各 LLM Provider 可提供自己的实现。
///
/// 默认提供 `EstimateCounter`，基于字符数/4 的启发式规则。
/// Provider 可实现此 trait 接入 tiktoken 等精确 tokenizer。
pub trait TokenCounter: Send + Sync {
    /// 计算纯文本的 token 数
    fn count_text(&self, text: &str) -> usize;

    /// 计算单条消息的 token 数（内容 token + 消息开销）
    fn count_message(&self, message: &Message) -> usize;

    /// 计算多条消息的 token 总数（各消息 token 之和）
    fn count_messages(&self, messages: &[Message]) -> usize {
        messages.iter().map(|m| self.count_message(m)).sum()
    }

    /// 计算工具定义列表的 token 数
    fn count_tool_definitions(&self, tools: &[crate::types::ToolDefinition]) -> usize;
}

/// 基于字符数的 token 估算计数器
#[derive(Debug, Clone)]
pub struct EstimateCounter {
    /// 每个 token 对应的平均字符数，默认 4.0
    chars_per_token: f32,
}

impl EstimateCounter {
    /// 使用默认比率（4.0 字符/token）创建
    pub fn new() -> Self {
        Self {
            chars_per_token: 4.0,
        }
    }

    /// 使用自定义比率创建
    pub fn with_ratio(chars_per_token: f32) -> Self {
        Self { chars_per_token }
    }
}

impl Default for EstimateCounter {
    fn default() -> Self {
        Self::new()
    }
}

impl TokenCounter for EstimateCounter {
    /// 计算纯文本的 token 数（字符数 / chars_per_token，向上取整）
    fn count_text(&self, text: &str) -> usize {
        if text.is_empty() {
            return 0;
        }
        let char_count = text.chars().count() as f32;
        (char_count / self.chars_per_token).ceil() as usize
    }

    /// 计算单条消息的 token 数
    fn count_message(&self, message: &Message) -> usize {
        let content_tokens: usize = message
            .all_text()
            .lines()
            .map(|line| self.count_text(line))
            .sum();
        content_tokens + MESSAGE_OVERHEAD_TOKENS
    }

    /// 计算多条消息的 token 总数
    fn count_messages(&self, messages: &[Message]) -> usize {
        messages.iter().map(|m| self.count_message(m)).sum()
    }

    /// 计算工具定义列表的 token 数
    fn count_tool_definitions(&self, tools: &[crate::types::ToolDefinition]) -> usize {
        tools
            .iter()
            .map(|tool| {
                let name_tokens = self.count_text(&tool.name);
                let desc_tokens = self.count_text(&tool.description);
                let schema_tokens = self.count_text(&tool.input_schema.to_string());
                name_tokens + desc_tokens + schema_tokens
            })
            .sum()
    }
}

// ─── 上下文组装器 ─────────────────────────────

/// system prompt 各部分之间的分隔符
const SYSTEM_PROMPT_SEPARATOR: &str = "\n\n---\n\n";

/// 上下文组装器：将 system prompt 各片段与对话历史组装为 LLM 消息序列
#[derive(Debug, Clone, Default)]
pub struct ContextAssembler {
    /// 基础系统提示词
    base_system_prompt: Option<String>,
    /// agent.md 文件内容
    agent_md_content: Option<String>,
    /// 额外的系统指令片段（可多个）
    extra_system_parts: Vec<String>,
}

/// 组装完成的上下文，包含消息序列和统计信息
#[derive(Debug, Clone)]
pub struct AssembledContext {
    /// 组装后的完整消息序列（System 消息在首位，后接对话历史）
    pub messages: Vec<Message>,
    /// 合并后的系统提示词全文（可能为空字符串）
    pub system_prompt: String,
    /// 估算的总 token 数
    pub total_tokens: usize,
    /// 消息总数
    pub message_count: usize,
}

impl ContextAssembler {
    /// 创建空的上下文组装器
    pub fn new() -> Self {
        Self {
            base_system_prompt: None,
            agent_md_content: None,
            extra_system_parts: Vec::new(),
        }
    }

    /// 设置基础系统提示词（Builder 模式，消费 self）
    pub fn with_base_prompt(mut self, prompt: String) -> Self {
        self.base_system_prompt = Some(prompt);
        self
    }

    /// 设置 agent.md 内容（Builder 模式，消费 self）
    pub fn with_agent_md(mut self, content: String) -> Self {
        self.agent_md_content = Some(content);
        self
    }

    /// 追加额外的系统指令片段
    pub fn add_extra_system_part(&mut self, part: String) {
        self.extra_system_parts.push(part);
    }

    /// 将所有有效的 system prompt 部分合并为单个字符串。
    /// 跳过 None 和空字符串，用 `\n\n---\n\n` 连接。
    /// 如果所有部分都为空，返回空字符串。
    fn build_system_prompt(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();

        if let Some(ref base) = self.base_system_prompt {
            let trimmed = base.trim();
            if !trimmed.is_empty() {
                parts.push(trimmed);
            }
        }

        if let Some(ref agent_md) = self.agent_md_content {
            let trimmed = agent_md.trim();
            if !trimmed.is_empty() {
                parts.push(trimmed);
            }
        }

        for extra in &self.extra_system_parts {
            let trimmed = extra.trim();
            if !trimmed.is_empty() {
                parts.push(trimmed);
            }
        }

        parts.join(SYSTEM_PROMPT_SEPARATOR)
    }

    /// 组装完整上下文。
    ///
    /// 流程：
    /// 1. 合并 system prompt 各部分（base + agent.md + extras）
    /// 2. 如果合并结果非空，创建 System 角色消息放首位
    /// 3. 追加 Conversation 中的历史消息（跳过 System 消息）
    /// 4. 使用 TokenCounter 计算 total_tokens
    pub fn assemble(
        &self,
        conversation: &Conversation,
        counter: &dyn TokenCounter,
    ) -> Result<AssembledContext> {
        let system_prompt = self.build_system_prompt();

        let mut messages: Vec<Message> = Vec::new();

        // 如果有合并后的 system prompt，创建 System 消息放首位
        if !system_prompt.is_empty() {
            messages.push(Message::system(system_prompt.clone()));
        }

        // 追加 Conversation 中的非 System 消息
        for msg in conversation.messages() {
            if msg.role == Role::System {
                continue;
            }
            messages.push(msg.clone());
        }

        // 使用 TokenCounter 估算总 token 数
        let total_tokens = counter.count_messages(&messages);
        let message_count = messages.len();

        Ok(AssembledContext {
            messages,
            system_prompt,
            total_tokens,
            message_count,
        })
    }
}

// ─── 测试 ─────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    /// 辅助函数：创建默认的 EstimateCounter（chars_per_token = 4.0）
    fn default_counter() -> EstimateCounter {
        EstimateCounter::new()
    }

    // ── 空对话 ──

    #[test]
    fn test_assemble_empty_conversation_no_system_prompt() {
        let assembler = ContextAssembler::new();
        let conv = Conversation::new();
        let counter = default_counter();

        let ctx = assembler.assemble(&conv, &counter).unwrap();

        assert!(ctx.messages.is_empty());
        assert!(ctx.system_prompt.is_empty());
        assert_eq!(ctx.total_tokens, 0);
        assert_eq!(ctx.message_count, 0);
    }

    #[test]
    fn test_assemble_empty_conversation_with_system_prompt() {
        let assembler =
            ContextAssembler::new().with_base_prompt("You are a coding assistant.".to_string());
        let conv = Conversation::new();
        let counter = default_counter();

        let ctx = assembler.assemble(&conv, &counter).unwrap();

        assert_eq!(ctx.messages.len(), 1);
        assert_eq!(ctx.messages[0].role, Role::System);
        assert_eq!(ctx.messages[0].all_text(), "You are a coding assistant.");
        assert_eq!(ctx.system_prompt, "You are a coding assistant.");
        assert_eq!(ctx.message_count, 1);
        assert!(ctx.total_tokens > 0);
    }

    // ── system prompt 合并 ──

    #[test]
    fn test_system_prompt_merge_base_and_agent_md() {
        let assembler = ContextAssembler::new()
            .with_base_prompt("Base prompt.".to_string())
            .with_agent_md("Agent instructions.".to_string());
        let conv = Conversation::new();
        let counter = default_counter();

        let ctx = assembler.assemble(&conv, &counter).unwrap();

        let expected = "Base prompt.\n\n---\n\nAgent instructions.";
        assert_eq!(ctx.system_prompt, expected);
        assert_eq!(ctx.messages.len(), 1);
        assert_eq!(ctx.messages[0].all_text(), expected);
    }

    #[test]
    fn test_system_prompt_merge_all_parts() {
        let mut assembler = ContextAssembler::new()
            .with_base_prompt("Base.".to_string())
            .with_agent_md("Agent.".to_string());
        assembler.add_extra_system_part("Extra1.".to_string());
        assembler.add_extra_system_part("Extra2.".to_string());
        let conv = Conversation::new();
        let counter = default_counter();

        let ctx = assembler.assemble(&conv, &counter).unwrap();

        let expected = "Base.\n\n---\n\nAgent.\n\n---\n\nExtra1.\n\n---\n\nExtra2.";
        assert_eq!(ctx.system_prompt, expected);
    }

    #[test]
    fn test_system_prompt_skips_none_and_empty() {
        // base_system_prompt 为 None, agent_md 为空字符串
        let mut assembler = ContextAssembler::new().with_agent_md("".to_string());
        assembler.add_extra_system_part("  ".to_string()); // 仅空白
        assembler.add_extra_system_part("Valid part.".to_string());
        let conv = Conversation::new();
        let counter = default_counter();

        let ctx = assembler.assemble(&conv, &counter).unwrap();

        assert_eq!(ctx.system_prompt, "Valid part.");
        assert_eq!(ctx.messages.len(), 1);
    }

    #[test]
    fn test_system_prompt_all_empty_no_system_message() {
        let mut assembler = ContextAssembler::new()
            .with_base_prompt("".to_string())
            .with_agent_md("  ".to_string());
        assembler.add_extra_system_part("".to_string());
        let conv = Conversation::new();
        let counter = default_counter();

        let ctx = assembler.assemble(&conv, &counter).unwrap();

        assert!(ctx.system_prompt.is_empty());
        assert!(ctx.messages.is_empty());
        assert_eq!(ctx.message_count, 0);
    }

    // ── 对话历史组装 ──

    #[test]
    fn test_assemble_full_conversation() {
        let assembler = ContextAssembler::new().with_base_prompt("You are helpful.".to_string());
        let mut conv = Conversation::new();
        conv.add_message(Message::user("Hello"));
        conv.add_message(Message::assistant("Hi there!"));
        conv.add_message(Message::user("How are you?"));
        let counter = default_counter();

        let ctx = assembler.assemble(&conv, &counter).unwrap();

        // System + 3 条对话消息 = 4
        assert_eq!(ctx.messages.len(), 4);
        assert_eq!(ctx.message_count, 4);
        // 首条必须是 System
        assert_eq!(ctx.messages[0].role, Role::System);
        assert_eq!(ctx.messages[0].all_text(), "You are helpful.");
        // 后续按对话顺序
        assert_eq!(ctx.messages[1].role, Role::User);
        assert_eq!(ctx.messages[1].all_text(), "Hello");
        assert_eq!(ctx.messages[2].role, Role::Assistant);
        assert_eq!(ctx.messages[2].all_text(), "Hi there!");
        assert_eq!(ctx.messages[3].role, Role::User);
        assert_eq!(ctx.messages[3].all_text(), "How are you?");
    }

    #[test]
    fn test_assemble_skips_system_messages_in_conversation() {
        let assembler = ContextAssembler::new().with_base_prompt("New system prompt.".to_string());
        let mut conv = Conversation::new();
        // 对话中手动添加了一条 System 消息（应被跳过）
        conv.add_message(Message::system("Old system prompt"));
        conv.add_message(Message::user("Hello"));
        let counter = default_counter();

        let ctx = assembler.assemble(&conv, &counter).unwrap();

        // 只有组装器注入的 System + 1 条 User = 2
        assert_eq!(ctx.messages.len(), 2);
        assert_eq!(ctx.messages[0].role, Role::System);
        assert_eq!(ctx.messages[0].all_text(), "New system prompt.");
        assert_eq!(ctx.messages[1].role, Role::User);
        assert_eq!(ctx.messages[1].all_text(), "Hello");
    }

    #[test]
    fn test_assemble_conversation_without_assembler_system_prompt() {
        // 组装器无 system prompt，但对话中有消息
        let assembler = ContextAssembler::new();
        let mut conv = Conversation::new();
        conv.add_message(Message::user("Hello"));
        conv.add_message(Message::assistant("Hi"));
        let counter = default_counter();

        let ctx = assembler.assemble(&conv, &counter).unwrap();

        // 无 System 消息，直接是 2 条对话
        assert_eq!(ctx.messages.len(), 2);
        assert_eq!(ctx.messages[0].role, Role::User);
        assert_eq!(ctx.messages[1].role, Role::Assistant);
        assert!(ctx.system_prompt.is_empty());
    }

    // ── token 计数 ──

    #[test]
    fn test_token_count_reflects_all_messages() {
        let assembler = ContextAssembler::new().with_base_prompt("System.".to_string());
        let mut conv = Conversation::new();
        conv.add_message(Message::user("Hello world"));
        let counter = default_counter();

        let ctx = assembler.assemble(&conv, &counter).unwrap();

        // total_tokens 应 > 0，由 EstimateCounter 计算
        assert!(ctx.total_tokens > 0);

        // 验证 total_tokens 等于 counter 对同一消息序列的计算结果
        let expected_tokens = counter.count_messages(&ctx.messages);
        assert_eq!(ctx.total_tokens, expected_tokens);
    }

    #[test]
    fn test_token_count_empty_is_zero() {
        let assembler = ContextAssembler::new();
        let conv = Conversation::new();
        let counter = default_counter();

        let ctx = assembler.assemble(&conv, &counter).unwrap();
        assert_eq!(ctx.total_tokens, 0);
    }

    // ── Builder 模式 ──

    #[test]
    fn test_builder_chaining() {
        let mut assembler = ContextAssembler::new()
            .with_base_prompt("Base.".to_string())
            .with_agent_md("Agent.".to_string());
        assembler.add_extra_system_part("Extra.".to_string());

        // 验证内部状态正确
        let prompt = assembler.build_system_prompt();
        assert_eq!(prompt, "Base.\n\n---\n\nAgent.\n\n---\n\nExtra.");
    }

    #[test]
    fn test_default_impl() {
        let assembler = ContextAssembler::default();
        let conv = Conversation::new();
        let counter = default_counter();

        let ctx = assembler.assemble(&conv, &counter).unwrap();
        assert!(ctx.messages.is_empty());
    }

    // ── EstimateCounter tests ──

    #[test]
    fn test_estimate_counter_new() {
        let counter = EstimateCounter::new();
        assert_eq!(counter.chars_per_token, 4.0);
    }

    #[test]
    fn test_estimate_counter_with_ratio() {
        let counter = EstimateCounter::with_ratio(3.0);
        assert_eq!(counter.chars_per_token, 3.0);
    }

    #[test]
    fn test_estimate_counter_default() {
        let counter = EstimateCounter::default();
        assert_eq!(counter.chars_per_token, 4.0);
    }

    #[test]
    fn test_count_text_empty() {
        let counter = EstimateCounter::new();
        assert_eq!(counter.count_text(""), 0);
    }

    #[test]
    fn test_count_text_short() {
        let counter = EstimateCounter::new();
        // 8 字符 / 4 = 2 tokens
        assert_eq!(counter.count_text("hello wo"), 2);
    }

    #[test]
    fn test_count_text_rounds_up() {
        let counter = EstimateCounter::new();
        // 7 字符 / 4 = 1.75 → 2 tokens（向上取整）
        assert_eq!(counter.count_text("hello w"), 2);
    }

    #[test]
    fn test_count_text_with_custom_ratio() {
        let counter = EstimateCounter::with_ratio(2.0);
        // 8 字符 / 2 = 4 tokens
        assert_eq!(counter.count_text("hello wo"), 4);
    }

    #[test]
    fn test_count_text_multibyte() {
        let counter = EstimateCounter::new();
        // 中文"你好"是 2 个字符
        assert_eq!(counter.count_text("你好"), 1);
    }
}

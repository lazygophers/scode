//! 上下文裁剪策略模块
//!
//! 提供 `ContextTruncator` trait 和 `SlidingWindowStrategy` 实现，
//! 用于在对话历史超过 token 或消息数限制时裁剪最旧的消息。

use scode_plugin::types::{ContentBlock, Message};
use scode_plugin::TokenCounter;

// ──────────────────────────────────────────
// ContextTruncator trait
// ──────────────────────────────────────────

/// 上下文裁剪策略 trait
///
/// 各种压缩策略（滑动窗口、摘要等）实现此 trait。
/// 为避免与 `scode_config::model::ContextStrategy` 枚举名冲突，
/// 此 trait 命名为 `ContextTruncator`。
pub trait ContextTruncator: Send + Sync {
    /// 对消息列表进行裁剪，使其满足 token 和消息数限制。
    ///
    /// # 参数
    /// - `messages`: 不含 system prompt 的消息列表
    /// - `system_tokens`: system prompt 已占用的 token 数
    /// - `max_tokens`: 总 token 上限（含 system prompt）
    /// - `counter`: token 计数器实例
    ///
    /// # 返回
    /// 裁剪后的消息列表，保持原始顺序
    fn truncate(
        &self,
        messages: Vec<Message>,
        system_tokens: usize,
        max_tokens: usize,
        counter: &dyn TokenCounter,
    ) -> Vec<Message>;
}

// ──────────────────────────────────────────
// SlidingWindowStrategy
// ──────────────────────────────────────────

/// 滑动窗口上下文压缩策略
///
/// 裁剪逻辑：
/// 1. 先按消息数裁剪：保留最后 `max_messages` 条
/// 2. 再按 token 数裁剪：从最旧消息开始移除，直到总 token 不超限
/// 3. 始终保留最后一条消息
/// 4. 工具调用和工具结果成对保留或成对移除
#[derive(Debug, Clone)]
pub struct SlidingWindowStrategy {
    /// 最大消息条数（来自 `ContextConfig::history_size`）
    max_messages: usize,
}

impl SlidingWindowStrategy {
    /// 创建滑动窗口策略
    ///
    /// # 参数
    /// - `max_messages`: 最大消息条数（对应 `ContextConfig::history_size`）
    pub fn new(max_messages: usize) -> Self {
        Self { max_messages }
    }
}

impl ContextTruncator for SlidingWindowStrategy {
    fn truncate(
        &self,
        messages: Vec<Message>,
        system_tokens: usize,
        max_tokens: usize,
        counter: &dyn TokenCounter,
    ) -> Vec<Message> {
        // 空列表直接返回
        if messages.is_empty() {
            return messages;
        }

        // ── 阶段 1: 按消息数裁剪 ──
        let mut msgs = if messages.len() > self.max_messages && self.max_messages > 0 {
            // 保留最后 max_messages 条
            let start = messages.len() - self.max_messages;
            messages[start..].to_vec()
        } else {
            messages
        };

        // 处理消息数裁剪后的工具对完整性
        msgs = ensure_tool_pairs_integrity(msgs);

        // ── 阶段 2: 按 token 数裁剪 ──
        // system prompt 已超限时，可用预算为 0，但仍保留最后一条
        let available_tokens = max_tokens.saturating_sub(system_tokens);

        let current_tokens = counter.count_messages(&msgs);
        if current_tokens <= available_tokens {
            return msgs;
        }

        // 需要裁剪 token
        let pairs = find_tool_call_pairs(&msgs);
        let mut removed: Vec<bool> = vec![false; msgs.len()];
        let last_index = msgs.len() - 1;

        // 从最旧的消息开始标记移除
        let mut i = 0;
        loop {
            // 重新计算剩余消息的 token 数
            let remaining: Vec<&Message> = msgs
                .iter()
                .enumerate()
                .filter(|(idx, _)| !removed[*idx])
                .map(|(_, m)| m)
                .collect();
            let remaining_tokens =
                counter.count_messages(&remaining.into_iter().cloned().collect::<Vec<_>>());

            if remaining_tokens <= available_tokens {
                break;
            }

            // 找下一个未移除的、非最后一条的消息
            while i < last_index && removed[i] {
                i += 1;
            }

            if i >= last_index {
                // 只剩最后一条，不能再裁剪
                break;
            }

            // 标记移除
            removed[i] = true;

            // 如果是工具对的一半，同时移除另一半
            if let Some(paired) = paired_index(i, &pairs) {
                if paired != last_index {
                    removed[paired] = true;
                } else {
                    // 配对的是最后一条消息，不能移除它
                    // 回退：不移除当前消息
                    removed[i] = false;
                    i += 1;
                    continue;
                }
            }

            i += 1;
        }

        // 按原始顺序收集未移除的消息
        msgs.into_iter()
            .enumerate()
            .filter(|(idx, _)| !removed[*idx])
            .map(|(_, m)| m)
            .collect()
    }
}

// ──────────────────────────────────────────
// 辅助函数
// ──────────────────────────────────────────

/// 找出消息列表中工具调用和对应工具结果的索引对
///
/// 遍历消息，对每个含 `ToolUse` 的消息，查找后续含对应
/// `ToolResult`（`tool_use_id` 匹配 `ToolUse::id`）的消息。
fn find_tool_call_pairs(messages: &[Message]) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();

    for (i, msg) in messages.iter().enumerate() {
        for block in &msg.content {
            if let ContentBlock::ToolUse { id, .. } = block {
                // 在后续消息中查找对应的 ToolResult
                for (j, result_msg) in messages.iter().enumerate().skip(i + 1) {
                    for result_block in &result_msg.content {
                        if let ContentBlock::ToolResult { tool_use_id, .. } = result_block {
                            if tool_use_id == id {
                                pairs.push((i, j));
                            }
                        }
                    }
                }
            }
        }
    }

    pairs
}

/// 返回配对消息的索引（如果该索引属于某个工具调用对）。
fn paired_index(index: usize, pairs: &[(usize, usize)]) -> Option<usize> {
    for &(call_idx, result_idx) in pairs {
        if index == call_idx {
            return Some(result_idx);
        }
        if index == result_idx {
            return Some(call_idx);
        }
    }
    None
}

/// 确保消息列表中的工具调用对完整
///
/// 在按消息数裁剪后，可能出现裁掉了工具调用但保留了结果（或反之）的情况。
/// 此函数移除所有不完整的工具对消息。
fn ensure_tool_pairs_integrity(messages: Vec<Message>) -> Vec<Message> {
    if messages.is_empty() {
        return messages;
    }

    let pairs = find_tool_call_pairs(&messages);
    let mut orphan_indices: Vec<usize> = Vec::new();

    // 找出有 ToolUse 但没有对应 ToolResult 的消息
    for (i, msg) in messages.iter().enumerate() {
        for block in &msg.content {
            match block {
                ContentBlock::ToolUse { id, .. } => {
                    let has_pair = pairs.iter().any(|&(call, _)| call == i);
                    if !has_pair {
                        // 检查对应的 ToolResult 是否存在于当前列表中
                        let has_result = messages.iter().any(|m| {
                            m.content.iter().any(|b| {
                                matches!(b, ContentBlock::ToolResult { tool_use_id, .. } if tool_use_id == id)
                            })
                        });
                        if !has_result {
                            orphan_indices.push(i);
                        }
                    }
                }
                ContentBlock::ToolResult { tool_use_id, .. } => {
                    let has_pair = pairs.iter().any(|&(_, result)| result == i);
                    if !has_pair {
                        // 检查对应的 ToolUse 是否存在于当前列表中
                        let has_call = messages.iter().any(|m| {
                            m.content.iter().any(|b| {
                                matches!(b, ContentBlock::ToolUse { id, .. } if id == tool_use_id)
                            })
                        });
                        if !has_call {
                            orphan_indices.push(i);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    if orphan_indices.is_empty() {
        return messages;
    }

    messages
        .into_iter()
        .enumerate()
        .filter(|(idx, _)| !orphan_indices.contains(idx))
        .map(|(_, m)| m)
        .collect()
}

// ──────────────────────────────────────────
// 测试
// ──────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use scode_plugin::{types::Role, EstimateCounter};

    /// 创建简单文本消息的辅助函数
    fn make_msg(role: Role, text: &str) -> Message {
        Message::text(role, text)
    }

    /// 创建含工具调用的助手消息
    fn make_tool_call_msg(tool_id: &str, tool_name: &str) -> Message {
        Message {
            id: uuid::Uuid::new_v4().to_string(),
            role: Role::Assistant,
            content: vec![ContentBlock::ToolUse {
                id: tool_id.to_string(),
                name: tool_name.to_string(),
                input: serde_json::json!({}),
            }],
            timestamp: chrono::Utc::now(),
            metadata: std::collections::HashMap::new(),
        }
    }

    /// 创建工具结果消息
    fn make_tool_result_msg(tool_id: &str, result: &str) -> Message {
        Message {
            id: uuid::Uuid::new_v4().to_string(),
            role: Role::Tool,
            content: vec![ContentBlock::ToolResult {
                tool_use_id: tool_id.to_string(),
                content: result.to_string(),
                is_error: false,
            }],
            timestamp: chrono::Utc::now(),
            metadata: std::collections::HashMap::new(),
        }
    }

    // ── 测试 1: 不需裁剪 ──

    #[test]
    fn test_no_truncation_needed() {
        let strategy = SlidingWindowStrategy::new(10);
        let counter = EstimateCounter::new();

        let messages = vec![
            make_msg(Role::User, "hello"),
            make_msg(Role::Assistant, "hi there"),
        ];

        let result = strategy.truncate(messages.clone(), 100, 200_000, &counter);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].all_text(), "hello");
        assert_eq!(result[1].all_text(), "hi there");
    }

    // ── 测试 2: 空消息列表 ──

    #[test]
    fn test_empty_messages() {
        let strategy = SlidingWindowStrategy::new(10);
        let counter = EstimateCounter::new();

        let result = strategy.truncate(vec![], 100, 200_000, &counter);
        assert!(result.is_empty());
    }

    // ── 测试 3: 按消息数裁剪 ──

    #[test]
    fn test_truncate_by_message_count() {
        let strategy = SlidingWindowStrategy::new(3);
        let counter = EstimateCounter::new();

        let messages = vec![
            make_msg(Role::User, "msg1"),
            make_msg(Role::Assistant, "msg2"),
            make_msg(Role::User, "msg3"),
            make_msg(Role::Assistant, "msg4"),
            make_msg(Role::User, "msg5"),
        ];

        let result = strategy.truncate(messages, 0, 200_000, &counter);
        // 保留最后 3 条: msg3, msg4, msg5
        assert_eq!(result.len(), 3);
        assert_eq!(result[0].all_text(), "msg3");
        assert_eq!(result[1].all_text(), "msg4");
        assert_eq!(result[2].all_text(), "msg5");
    }

    // ── 测试 4: 按 token 数裁剪 ──

    #[test]
    fn test_truncate_by_token_count() {
        let strategy = SlidingWindowStrategy::new(100); // 不限消息数
        let counter = EstimateCounter::new();

        // EstimateCounter: 4 chars/token + MESSAGE_OVERHEAD_TOKENS(4)
        // "a" * 100 = 100 chars -> 25 tokens + 4 overhead = 29 tokens per msg
        let messages = vec![
            make_msg(Role::User, &"a".repeat(100)),      // ~29 tokens
            make_msg(Role::Assistant, &"b".repeat(100)), // ~29 tokens
            make_msg(Role::User, &"c".repeat(100)),      // ~29 tokens
            make_msg(Role::Assistant, &"d".repeat(100)), // ~29 tokens
            make_msg(Role::User, &"e".repeat(100)),      // ~29 tokens
        ];

        let system_tokens = 10;
        // 总预算只够 ~3 条消息: 10 + 29*3 = 97
        let max_tokens = 100;

        let result = strategy.truncate(messages, system_tokens, max_tokens, &counter);
        // 应裁掉最旧的消息直到满足限制
        assert!(result.len() < 5);
        // 最后一条必须保留
        assert_eq!(result.last().unwrap().all_text(), "e".repeat(100));
        // 验证总 token 不超限
        let total = system_tokens + counter.count_messages(&result);
        assert!(total <= max_tokens);
    }

    // ── 测试 5: 始终保留最后一条 ──

    #[test]
    fn test_always_keep_last_message() {
        let strategy = SlidingWindowStrategy::new(100);
        let counter = EstimateCounter::new();

        // 创建一条很大的最后消息
        let messages = vec![
            make_msg(Role::User, "short"),
            make_msg(Role::User, &"x".repeat(1000)), // 很大的最后一条
        ];

        // 预算非常小，但最后一条应保留
        let result = strategy.truncate(messages, 0, 50, &counter);
        assert!(!result.is_empty());
        assert_eq!(result.last().unwrap().all_text(), "x".repeat(1000));
    }

    // ── 测试 6: 工具调用对成对移除 ──

    #[test]
    fn test_tool_pairs_removed_together() {
        let strategy = SlidingWindowStrategy::new(100);
        let counter = EstimateCounter::new();

        let messages = vec![
            make_msg(Role::User, "please use tool"),
            make_tool_call_msg("tc1", "read_file"),
            make_tool_result_msg("tc1", &"file content here ".repeat(20)),
            make_msg(Role::Assistant, "done"),
            make_msg(Role::User, "thanks"),
        ];

        // 足够小的预算，迫使裁剪旧消息
        let system_tokens = 0;
        let max_tokens = 50;

        let result = strategy.truncate(messages, system_tokens, max_tokens, &counter);

        // 验证: 不能出现只有 tool_call 没有 tool_result 的情况
        let has_tool_call = result.iter().any(|m| {
            m.content
                .iter()
                .any(|b| matches!(b, ContentBlock::ToolUse { .. }))
        });
        let has_tool_result = result.iter().any(|m| {
            m.content
                .iter()
                .any(|b| matches!(b, ContentBlock::ToolResult { .. }))
        });

        // 要么都有，要么都没有
        assert_eq!(
            has_tool_call, has_tool_result,
            "tool call and tool result must be kept or removed together"
        );

        // 最后一条消息保留
        assert_eq!(result.last().unwrap().all_text(), "thanks");
    }

    // ── 测试 7: 仅一条消息 ──

    #[test]
    fn test_single_message() {
        let strategy = SlidingWindowStrategy::new(10);
        let counter = EstimateCounter::new();

        let messages = vec![make_msg(Role::User, "only one")];

        // 即使超限也保留
        let result = strategy.truncate(messages, 0, 1, &counter);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].all_text(), "only one");
    }

    // ── 测试 8: 消息数裁剪后工具对断裂修复 ──

    #[test]
    fn test_message_count_truncation_breaks_tool_pair() {
        let strategy = SlidingWindowStrategy::new(3);
        let counter = EstimateCounter::new();

        // 工具调用在位置 1，工具结果在位置 2
        // 按消息数 max=3 裁剪后保留最后 3 条 [idx 2, 3, 4]
        // 工具调用 idx=1 被裁掉，工具结果 idx=2 成为孤儿
        let messages = vec![
            make_msg(Role::User, "start"),              // idx 0
            make_tool_call_msg("tc1", "search"),        // idx 1
            make_tool_result_msg("tc1", "result data"), // idx 2
            make_msg(Role::Assistant, "found it"),      // idx 3
            make_msg(Role::User, "next question"),      // idx 4
        ];

        let result = strategy.truncate(messages, 0, 200_000, &counter);

        // 孤立的 tool_result 应被移除
        let has_orphan_result = result.iter().any(|m| {
            m.content.iter().any(|b| {
                matches!(b, ContentBlock::ToolResult { tool_use_id, .. } if tool_use_id == "tc1")
            })
        });
        assert!(
            !has_orphan_result,
            "orphaned tool result should be removed after message count truncation"
        );

        // 最后一条消息保留
        assert_eq!(result.last().unwrap().all_text(), "next question");
    }

    // ── 测试 9: find_tool_call_pairs 辅助函数 ──

    #[test]
    fn test_find_tool_call_pairs() {
        let messages = vec![
            make_msg(Role::User, "hi"),
            make_tool_call_msg("tc1", "tool_a"),
            make_tool_result_msg("tc1", "result_a"),
            make_tool_call_msg("tc2", "tool_b"),
            make_tool_result_msg("tc2", "result_b"),
            make_msg(Role::Assistant, "done"),
        ];

        let pairs = find_tool_call_pairs(&messages);
        assert_eq!(pairs.len(), 2);
        assert!(pairs.contains(&(1, 2)));
        assert!(pairs.contains(&(3, 4)));
    }

    // ── 测试 10: 未超限原样返回 ──

    #[test]
    fn test_within_limits_returns_unchanged() {
        let strategy = SlidingWindowStrategy::new(50);
        let counter = EstimateCounter::new();

        let messages = vec![
            make_msg(Role::User, "hello"),
            make_msg(Role::Assistant, "world"),
            make_msg(Role::User, "foo"),
        ];

        let result = strategy.truncate(messages.clone(), 100, 200_000, &counter);
        assert_eq!(result.len(), 3);
        // 验证消息内容和顺序不变
        for (orig, res) in messages.iter().zip(result.iter()) {
            assert_eq!(orig.all_text(), res.all_text());
        }
    }
}

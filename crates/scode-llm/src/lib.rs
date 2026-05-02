//! scode-llm: Token 计数、滑动窗口、重试

pub mod context;
pub mod retry;

// Re-export TokenCounter from scode-plugin
pub use scode_plugin::{
    EstimateCounter, TokenCounter, IMAGE_ESTIMATE_TOKENS, MESSAGE_OVERHEAD_TOKENS,
    TOOL_CALL_OVERHEAD_TOKENS,
};

// Re-export context truncation types
pub use context::{ContextTruncator, SlidingWindowStrategy};

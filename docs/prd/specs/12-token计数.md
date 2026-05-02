# 12-token计数

## 元信息
- 依赖: [01-项目脚手架, 02-错误与日志, 06-插件trait, 08-消息总线, 09-ToolUse协议]
- 产出:
  - `crates/scode-llm/Cargo.toml`（修改，添加 scode-plugin 依赖）
  - `crates/scode-llm/src/token_count.rs`（新建）
  - `crates/scode-llm/src/lib.rs`（修改，导出 token_count 模块）
- 预计代码行数: ~280
- 验收命令: `cargo test -p scode-llm`

## 目标
实现 token 计数框架，为上下文窗口管理提供 token 数估算能力。定义 `TokenCounter` trait 和默认的 `EstimateCounter`（基于字符数/4 的启发式规则），供各 LLM Provider 提供自己的实现或回退到默认估算。

## 约束
- MUST: `TokenCounter` trait 满足 `Send + Sync`
- MUST: `EstimateCounter` 默认 `chars_per_token = 4.0`
- MUST: 中文字符按字符数计（`str::chars().count()`），不按字节数
- MUST: 空字符串返回 0
- MUST: `count_messages` 等于所有消息 token 之和
- MUST: 每条消息额外计入 `MESSAGE_OVERHEAD_TOKENS`（4）固定开销
- MUST: 工具调用/结果额外计入 `TOOL_CALL_OVERHEAD_TOKENS`（10）固定开销
- MUST NOT: 不引入本 spec 未列出的外部依赖
- MUST NOT: 不修改 `scode-plugin` 中的类型定义
- 只修改以下文件: `crates/scode-llm/Cargo.toml`, `crates/scode-llm/src/token_count.rs`, `crates/scode-llm/src/lib.rs`

## 前置知识

06-插件trait 产出了 `Message`、`ContentBlock`、`ToolDefinition`：

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentBlock {
    Text { text: String },
    ToolUse {
        id: String,
        name: String,
        input: serde_json::Value,
    },
    ToolResult {
        tool_use_id: String,
        content: String,
        is_error: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub content: Vec<ContentBlock>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}
```

01-项目脚手架 产出了 `crates/scode-llm/`，当前为空壳：

```
crates/scode-llm/
├── Cargo.toml
└── src/
    └── lib.rs    # 空的 lib 入口
```

## 文件清单

| 文件路径 | 操作 | 说明 |
|---------|------|------|
| `crates/scode-llm/Cargo.toml` | 修改 | 添加 `scode-plugin` 依赖 |
| `crates/scode-llm/src/token_count.rs` | 新建 | TokenCounter trait + EstimateCounter 实现 |
| `crates/scode-llm/src/lib.rs` | 修改 | 导出 token_count 模块 |

## 数据结构

```rust
// ─── 常量 ───────────────────────────────────────

/// 每条消息的固定开销 token 数（role 标记等）
pub const MESSAGE_OVERHEAD_TOKENS: usize = 4;

/// 工具调用/工具结果的固定开销 token 数
pub const TOOL_CALL_OVERHEAD_TOKENS: usize = 10;

/// 图片内容的固定估算 token 数
pub const IMAGE_ESTIMATE_TOKENS: usize = 1000;

// ─── EstimateCounter ────────────────────────────

/// 基于字符数的 token 估算计数器
#[derive(Debug, Clone)]
pub struct EstimateCounter {
    /// 每个 token 对应的平均字符数，默认 4.0
    chars_per_token: f32,
}
```

## 函数签名

```rust
// ─── TokenCounter trait ─────────────────────────

/// Token 计数 trait，各 LLM Provider 可提供自己的实现
pub trait TokenCounter: Send + Sync {
    /// 计算纯文本的 token 数
    fn count_text(&self, text: &str) -> usize;

    /// 计算单条消息的 token 数（含消息开销）
    fn count_message(&self, message: &Message) -> usize;

    /// 计算多条消息的 token 总数
    fn count_messages(&self, messages: &[Message]) -> usize;

    /// 计算工具定义列表的 token 数
    fn count_tool_definitions(&self, tools: &[ToolDefinition]) -> usize;
}

// ─── EstimateCounter 方法 ───────────────────────

impl EstimateCounter {
    /// 使用默认比率（4.0 字符/token）创建
    pub fn new() -> Self;

    /// 使用自定义比率创建
    pub fn with_ratio(chars_per_token: f32) -> Self;
}

impl Default for EstimateCounter { ... }
impl TokenCounter for EstimateCounter { ... }
```

## 实现步骤 [含完整代码]

### 步骤 1: 修改 `crates/scode-llm/Cargo.toml`

在 `[dependencies]` 中添加 `scode-plugin` 和 `serde_json` 依赖：

```toml
[dependencies]
scode-plugin = { path = "../scode-plugin" }
serde_json.workspace = true
```

> 注：`serde_json` 已在 workspace.dependencies 中声明（spec 01）。

### 步骤 2: 新建 `crates/scode-llm/src/token_count.rs`

```rust
//! Token 计数框架
//!
//! 提供 `TokenCounter` trait 和默认的 `EstimateCounter` 实现。
//! `EstimateCounter` 使用字符数 / chars_per_token 的启发式规则估算 token 数，
//! 适用于没有公开 tokenizer 的 LLM（如 Anthropic Claude）。

use scode_plugin::types::{ContentBlock, Message, ToolDefinition};

// ─── 常量 ───────────────────────────────────────

/// 每条消息的固定开销 token 数（role 标记、消息分隔符等）
pub const MESSAGE_OVERHEAD_TOKENS: usize = 4;

/// 工具调用或工具结果的固定开销 token 数（函数调用结构等）
pub const TOOL_CALL_OVERHEAD_TOKENS: usize = 10;

/// 图片内容的固定估算 token 数
pub const IMAGE_ESTIMATE_TOKENS: usize = 1000;

// ─── TokenCounter trait ─────────────────────────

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

    /// 计算工具定义列表的 token 总数
    fn count_tool_definitions(&self, tools: &[ToolDefinition]) -> usize {
        tools.iter().map(|t| self.count_tool_definition(t)).sum()
    }

    /// 计算单个工具定义的 token 数
    fn count_tool_definition(&self, tool: &ToolDefinition) -> usize {
        let name_tokens = self.count_text(&tool.name);
        let desc_tokens = self.count_text(&tool.description);
        let schema_str = serde_json::to_string(&tool.input_schema).unwrap_or_default();
        let schema_tokens = self.count_text(&schema_str);
        name_tokens + desc_tokens + schema_tokens
    }
}

// ─── EstimateCounter ────────────────────────────

/// 基于字符数的 token 估算计数器。
///
/// 使用 `ceil(字符数 / chars_per_token)` 公式估算 token 数。
/// 中文和英文均按 `str::chars().count()` 统计字符数（非字节数）。
///
/// # 默认值
/// - `chars_per_token = 4.0`（Anthropic 官方建议）
#[derive(Debug, Clone)]
pub struct EstimateCounter {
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
    ///
    /// # Panics
    /// `chars_per_token` 必须大于 0
    pub fn with_ratio(chars_per_token: f32) -> Self {
        assert!(
            chars_per_token > 0.0,
            "chars_per_token must be positive, got {chars_per_token}"
        );
        Self { chars_per_token }
    }

    /// 估算文本的 token 数: ceil(字符数 / chars_per_token)
    fn estimate_text_tokens(&self, text: &str) -> usize {
        let char_count = text.chars().count();
        if char_count == 0 {
            return 0;
        }
        (char_count as f32 / self.chars_per_token).ceil() as usize
    }

    /// 计算单个 ContentBlock 的 token 数
    fn count_content_block(&self, block: &ContentBlock) -> usize {
        match block {
            ContentBlock::Text { text } => self.estimate_text_tokens(text),
            ContentBlock::ToolUse { id: _, name, input } => {
                let name_tokens = self.estimate_text_tokens(name);
                let input_str = serde_json::to_string(input).unwrap_or_default();
                let input_tokens = self.estimate_text_tokens(&input_str);
                name_tokens + input_tokens + TOOL_CALL_OVERHEAD_TOKENS
            }
            ContentBlock::ToolResult {
                tool_use_id: _,
                content,
                is_error: _,
            } => {
                let content_tokens = self.estimate_text_tokens(content);
                content_tokens + TOOL_CALL_OVERHEAD_TOKENS
            }
        }
    }
}

impl Default for EstimateCounter {
    fn default() -> Self {
        Self::new()
    }
}

impl TokenCounter for EstimateCounter {
    fn count_text(&self, text: &str) -> usize {
        self.estimate_text_tokens(text)
    }

    fn count_message(&self, message: &Message) -> usize {
        let content_tokens: usize = message
            .content
            .iter()
            .map(|block| self.count_content_block(block))
            .sum();
        content_tokens + MESSAGE_OVERHEAD_TOKENS
    }

    fn count_messages(&self, messages: &[Message]) -> usize {
        messages.iter().map(|m| self.count_message(m)).sum()
    }

    fn count_tool_definitions(&self, tools: &[ToolDefinition]) -> usize {
        tools.iter().map(|t| self.count_tool_definition(t)).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scode_plugin::types::Role;

    // ─── count_text 基础测试 ────────────────────

    #[test]
    fn test_empty_string_returns_zero() {
        let counter = EstimateCounter::new();
        assert_eq!(counter.count_text(""), 0);
    }

    #[test]
    fn test_hello_world() {
        // "Hello world" = 11 字符, ceil(11 / 4.0) = ceil(2.75) = 3
        let counter = EstimateCounter::new();
        assert_eq!(counter.count_text("Hello world"), 3);
    }

    #[test]
    fn test_exact_multiple() {
        // "abcd" = 4 字符, ceil(4 / 4.0) = 1
        let counter = EstimateCounter::new();
        assert_eq!(counter.count_text("abcd"), 1);
    }

    #[test]
    fn test_single_char() {
        // "a" = 1 字符, ceil(1 / 4.0) = 1
        let counter = EstimateCounter::new();
        assert_eq!(counter.count_text("a"), 1);
    }

    #[test]
    fn test_chinese_text() {
        // "你好世界" = 4 个字符（chars），ceil(4 / 4.0) = 1
        let counter = EstimateCounter::new();
        assert_eq!(counter.count_text("你好世界"), 1);
    }

    #[test]
    fn test_chinese_long_text() {
        // "这是一个测试字符串" = 9 字符, ceil(9 / 4.0) = ceil(2.25) = 3
        let counter = EstimateCounter::new();
        assert_eq!(counter.count_text("这是一个测试字符串"), 3);
    }

    #[test]
    fn test_mixed_text() {
        // "Hello你好" = 7 字符, ceil(7 / 4.0) = ceil(1.75) = 2
        let counter = EstimateCounter::new();
        assert_eq!(counter.count_text("Hello你好"), 2);
    }

    #[test]
    fn test_custom_ratio() {
        // "Hello world" = 11 字符, ceil(11 / 2.0) = ceil(5.5) = 6
        let counter = EstimateCounter::with_ratio(2.0);
        assert_eq!(counter.count_text("Hello world"), 6);
    }

    // ─── count_message 测试 ─────────────────────

    #[test]
    fn test_simple_text_message() {
        // "Hello world" = 3 tokens + MESSAGE_OVERHEAD_TOKENS(4) = 7
        let counter = EstimateCounter::new();
        let msg = Message::text(Role::User, "Hello world");
        assert_eq!(counter.count_message(&msg), 7);
    }

    #[test]
    fn test_empty_text_message() {
        // "" = 0 tokens + MESSAGE_OVERHEAD_TOKENS(4) = 4
        let counter = EstimateCounter::new();
        let msg = Message::text(Role::User, "");
        assert_eq!(counter.count_message(&msg), 4);
    }

    #[test]
    fn test_message_with_tool_use() {
        let counter = EstimateCounter::new();
        let msg = Message {
            role: Role::Assistant,
            content: vec![ContentBlock::ToolUse {
                id: "call_1".to_string(),
                name: "read_file".to_string(),
                input: serde_json::json!({"path": "/tmp/test.txt"}),
            }],
        };
        // name "read_file" = 9 chars -> ceil(9/4) = 3
        // input json {"path":"/tmp/test.txt"} 序列化后约 24 chars -> ceil(24/4) = 6
        // 3 + 6 + TOOL_CALL_OVERHEAD(10) + MESSAGE_OVERHEAD(4) = 23
        let result = counter.count_message(&msg);
        // 具体值取决于 serde_json 的序列化格式，验证结构正确
        assert!(result > MESSAGE_OVERHEAD_TOKENS + TOOL_CALL_OVERHEAD_TOKENS);
    }

    #[test]
    fn test_message_with_tool_result() {
        let counter = EstimateCounter::new();
        let msg = Message {
            role: Role::Tool,
            content: vec![ContentBlock::ToolResult {
                tool_use_id: "call_1".to_string(),
                content: "file content here".to_string(),
                is_error: false,
            }],
        };
        // "file content here" = 17 chars -> ceil(17/4) = 5
        // 5 + TOOL_CALL_OVERHEAD(10) + MESSAGE_OVERHEAD(4) = 19
        assert_eq!(counter.count_message(&msg), 19);
    }

    #[test]
    fn test_message_with_multiple_blocks() {
        let counter = EstimateCounter::new();
        let msg = Message {
            role: Role::Assistant,
            content: vec![
                ContentBlock::Text {
                    text: "I will read the file.".to_string(),
                },
                ContentBlock::ToolUse {
                    id: "call_1".to_string(),
                    name: "read".to_string(),
                    input: serde_json::json!({}),
                },
            ],
        };
        // Text: "I will read the file." = 21 chars -> ceil(21/4) = 6
        // ToolUse: "read" = 4 chars -> ceil(4/4) = 1
        //          "{}" = 2 chars -> ceil(2/4) = 1
        //          1 + 1 + TOOL_CALL_OVERHEAD(10) = 12
        // total: 6 + 12 + MESSAGE_OVERHEAD(4) = 22
        assert_eq!(counter.count_message(&msg), 22);
    }

    // ─── count_messages 测试 ────────────────────

    #[test]
    fn test_count_messages_empty() {
        let counter = EstimateCounter::new();
        assert_eq!(counter.count_messages(&[]), 0);
    }

    #[test]
    fn test_count_messages_sum() {
        let counter = EstimateCounter::new();
        let messages = vec![
            Message::text(Role::User, "Hello world"),      // 3 + 4 = 7
            Message::text(Role::Assistant, "Hi there"),     // ceil(8/4)=2 + 4 = 6
        ];
        // 7 + 6 = 13
        assert_eq!(counter.count_messages(&messages), 13);
    }

    // ─── count_tool_definitions 测试 ────────────

    #[test]
    fn test_count_tool_definitions_empty() {
        let counter = EstimateCounter::new();
        assert_eq!(counter.count_tool_definitions(&[]), 0);
    }

    #[test]
    fn test_count_single_tool_definition() {
        let counter = EstimateCounter::new();
        let tool = ToolDefinition {
            name: "read_file".to_string(),
            description: "Read a file from disk".to_string(),
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" }
                },
                "required": ["path"]
            }),
        };
        let result = counter.count_tool_definitions(&[tool]);
        // name: "read_file" = 9 -> ceil(9/4) = 3
        // description: "Read a file from disk" = 21 -> ceil(21/4) = 6
        // schema json string: 非空 -> > 0
        // total > 9
        assert!(result > 9);
    }

    // ─── Default trait 测试 ─────────────────────

    #[test]
    fn test_default_same_as_new() {
        let a = EstimateCounter::new();
        let b = EstimateCounter::default();
        assert_eq!(a.count_text("test"), b.count_text("test"));
    }

    // ─── with_ratio 边界测试 ────────────────────

    #[test]
    #[should_panic(expected = "chars_per_token must be positive")]
    fn test_zero_ratio_panics() {
        EstimateCounter::with_ratio(0.0);
    }

    #[test]
    #[should_panic(expected = "chars_per_token must be positive")]
    fn test_negative_ratio_panics() {
        EstimateCounter::with_ratio(-1.0);
    }

    // ─── Send + Sync 编译期检查 ─────────────────

    #[test]
    fn test_estimate_counter_is_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<EstimateCounter>();
    }

    #[test]
    fn test_trait_object_is_send_sync() {
        fn assert_send_sync<T: Send + Sync + ?Sized>() {}
        assert_send_sync::<dyn TokenCounter>();
    }
}
```

### 步骤 3: 修改 `crates/scode-llm/src/lib.rs`

```rust
pub mod token_count;

pub use token_count::{
    EstimateCounter, TokenCounter,
    IMAGE_ESTIMATE_TOKENS, MESSAGE_OVERHEAD_TOKENS, TOOL_CALL_OVERHEAD_TOKENS,
};
```

## 测试用例 [具体数值断言]

| 测试名 | 输入 | 预期结果 | 说明 |
|--------|------|---------|------|
| `test_empty_string_returns_zero` | `""` | `0` | 空字符串返回 0 |
| `test_hello_world` | `"Hello world"` | `3` | 11 chars / 4.0 = 2.75 → ceil → 3 |
| `test_exact_multiple` | `"abcd"` | `1` | 4 chars / 4.0 = 1.0 → 1 |
| `test_single_char` | `"a"` | `1` | 1 char → ceil(0.25) = 1 |
| `test_chinese_text` | `"你好世界"` | `1` | 4 chars / 4.0 = 1 |
| `test_chinese_long_text` | `"这是一个测试字符串"` | `3` | 9 chars / 4.0 = 2.25 → 3 |
| `test_mixed_text` | `"Hello你好"` | `2` | 7 chars / 4.0 = 1.75 → 2 |
| `test_custom_ratio` | `"Hello world"`, ratio=2.0 | `6` | 11 / 2.0 = 5.5 → 6 |
| `test_simple_text_message` | `Message::text(User, "Hello world")` | `7` | 3 + overhead(4) |
| `test_empty_text_message` | `Message::text(User, "")` | `4` | 0 + overhead(4) |
| `test_message_with_tool_result` | `ToolResult { content: "file content here" }` | `19` | 5 + 10 + 4 |
| `test_message_with_multiple_blocks` | Text + ToolUse | `22` | 6 + 12 + 4 |
| `test_count_messages_empty` | `&[]` | `0` | 无消息 |
| `test_count_messages_sum` | 2 条文本消息 | `13` | 7 + 6 |
| `test_count_tool_definitions_empty` | `&[]` | `0` | 无工具 |
| `test_zero_ratio_panics` | ratio=0.0 | panic | 不允许 0 |
| `test_negative_ratio_panics` | ratio=-1.0 | panic | 不允许负数 |
| `test_estimate_counter_is_send_sync` | 编译期 | 通过 | Send+Sync 约束 |
| `test_trait_object_is_send_sync` | 编译期 | 通过 | dyn TokenCounter Send+Sync |

## 验收标准
1. `cargo test -p scode-llm` 全部通过
2. `cargo clippy -p scode-llm -- -D warnings` 无警告
3. `EstimateCounter::new()` 的 `chars_per_token` 为 4.0
4. 空字符串 `count_text("")` 返回 0
5. `"Hello world"` → 3 tokens
6. 中文 `"你好世界"` → 1 token（按 4 字符计）
7. `count_messages` 等于各消息 `count_message` 之和
8. `TokenCounter` trait object 满足 `Send + Sync`
9. `EstimateCounter` 实现了 `Default`

## 边界与异常
- **超长文本**: `usize` 可表示到 2^64-1，正常使用不会溢出
- **纯空白文本**: 空格/换行也算字符，`"    "` (4 spaces) → 1 token
- **特殊 Unicode**: emoji 等按 `chars().count()` 计，一个 emoji 算 1 字符
- **serde_json 序列化失败**: `unwrap_or_default()` 回退空字符串 → 0 tokens（不会 panic）
- **chars_per_token = 0 或负数**: `with_ratio` 中 `assert!` 会 panic，使用方应保证正值
- **未来扩展**: spec 06 的 `ContentBlock` 后续可能增加 `Thinking` 和 `Image` 变体；届时需在 `count_content_block` 的 match 中新增分支。当前 Rust 编译器会对非穷尽 match 报错，确保不会遗漏

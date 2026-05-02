# 26-Slash 命令注册与解析

## 元信息
- 依赖: [01-项目脚手架, 02-错误与日志, 03-配置模型, 08-消息总线, 21-TUI布局框架]
- 产出:
  - `crates/scode-cmd/Cargo.toml`（修改）
  - `crates/scode-cmd/src/parser.rs`（新建）
  - `crates/scode-cmd/src/registry.rs`（新建）
  - `crates/scode-cmd/src/types.rs`（新建）
  - `crates/scode-cmd/src/lib.rs`（修改）
- 预计代码行数: ~500
- 验收命令: `cargo test -p scode-cmd`

## 目标
实现 slash 命令的注册框架和解析器。提供 `CommandRegistry`（注册/查找/执行命令）、`CommandHandler` trait（命令处理接口）、纯函数解析器（从输入文本提取命令名和参数）。不包含具体内置命令实现（spec 27）。

## 约束
- MUST: 解析器是纯函数，不持有状态，易于测试
- MUST: 命令名不含 `/` 前缀（注册 `"help"` 而非 `"/help"`）
- MUST: 命令名大小写不敏感（`/Help` 与 `/help` 等价）
- MUST: 输入以 `/` 开头视为命令
- MUST: `/` 后跟空格或为空时视为无效命令
- MUST: 未知命令返回错误提示
- MUST: `CommandHandler` 满足 `Send + Sync`
- MUST: 所有公开方法的错误统一使用 `scode_core::Result<T>`
- MUST: 插件可通过 `CommandRegistry::register` 注册自定义命令
- MUST NOT: 不包含具体内置命令实现（那是 spec 27）
- MUST NOT: 不引入本 spec 未列出的外部依赖
- 只修改以下文件: `crates/scode-cmd/Cargo.toml`, `crates/scode-cmd/src/parser.rs`, `crates/scode-cmd/src/registry.rs`, `crates/scode-cmd/src/types.rs`, `crates/scode-cmd/src/lib.rs`

## 前置知识

02-错误与日志 产出了 `ScodeError` 和 `Result<T>`:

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
    // ...其他变体
}

pub type Result<T> = std::result::Result<T, ScodeError>;
```

03-配置模型 产出了 `ScodeConfig`:

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScodeConfig {
    pub general: GeneralConfig,
    pub llm: LlmConfig,
    pub plugins: PluginConfig,
    pub keybindings: KeybindingsConfig,
}
```

08-消息总线 产出了 `MessageBus`:

```rust
pub struct MessageBus { /* ... */ }

impl MessageBus {
    pub fn publish(&self, event: BusEvent) -> usize;
    pub fn subscribe(&self) -> BusReceiver;
}
```

21-TUI布局框架 产出了 `AppMode`:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    Normal,
    Settings,
    Help,
}
```

01-项目脚手架 产出了 `crates/scode-cmd/`，当前结构：

```
scode/
├── Cargo.toml                       # workspace 根
├── crates/
│   └── scode-cmd/
│       ├── Cargo.toml
│       └── src/
│           └── lib.rs               # 空的 lib 入口
```

## 文件清单

| 文件路径 | 操作 | 说明 |
|---------|------|------|
| `crates/scode-cmd/Cargo.toml` | 修改 | 添加 scode-core, scode-config, scode-tui 依赖 |
| `crates/scode-cmd/src/types.rs` | 新建 | `CommandDef`, `CommandResult`, `CommandContext`, `CommandHandler` trait |
| `crates/scode-cmd/src/parser.rs` | 新建 | 纯函数解析器 `parse_command_input` |
| `crates/scode-cmd/src/registry.rs` | 新建 | `CommandRegistry` 注册表 |
| `crates/scode-cmd/src/lib.rs` | 修改 | 导出所有子模块 |

## 数据结构

```rust
// crates/scode-cmd/src/types.rs

use scode_config::ScodeConfig;
use scode_core::Result;
use scode_core::bus::MessageBus;
use scode_tui::AppMode;

// ──────────────────────────────────────────
// 命令处理 trait
// ──────────────────────────────────────────

/// 命令处理器 trait
///
/// 每个 slash 命令需实现此 trait。
/// `execute` 接收参数字符串和命令上下文，返回命令结果。
pub trait CommandHandler: Send + Sync {
    /// 执行命令
    ///
    /// # Arguments
    /// - `args`: 命令参数（`/command` 之后的文本，已 trim）
    /// - `ctx`: 命令执行上下文
    fn execute(&self, args: &str, ctx: &mut CommandContext) -> Result<CommandResult>;
}

// ──────────────────────────────────────────
// 命令上下文
// ──────────────────────────────────────────

/// 传给 handler 的执行环境
///
/// 包含命令执行所需的全局资源引用。
/// 后续 spec 可扩展字段。
pub struct CommandContext<'a> {
    /// 应用配置
    pub config: &'a ScodeConfig,
    /// 消息总线
    pub bus: &'a MessageBus,
}

// ──────────────────────────────────────────
// 命令定义
// ──────────────────────────────────────────

/// 单个 slash 命令的定义
///
/// 包含命令元数据和处理器。
/// `name` 不含 `/` 前缀（如 `"help"` 而非 `"/help"`）。
pub struct CommandDef {
    /// 命令名（不含 `/`，如 `"help"`）
    pub name: String,
    /// 命令简介（如 `"显示帮助"`）
    pub description: String,
    /// 使用方式（如 `"/help [command]"`）
    pub usage: String,
    /// 命令处理器
    pub handler: Box<dyn CommandHandler>,
}

impl std::fmt::Debug for CommandDef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommandDef")
            .field("name", &self.name)
            .field("description", &self.description)
            .field("usage", &self.usage)
            .finish()
    }
}

// ──────────────────────────────────────────
// 命令结果
// ──────────────────────────────────────────

/// 命令执行后的结果
///
/// 决定 TUI 如何响应命令：显示消息、切换模式、退出等。
#[derive(Debug, Clone, PartialEq)]
pub enum CommandResult {
    /// 显示一条消息
    Message(String),
    /// 显示多条消息
    Messages(Vec<String>),
    /// 清屏
    ClearScreen,
    /// 切换应用模式
    SwitchMode(AppMode),
    /// 更新配置（用新配置替换当前配置）
    UpdateConfig(Box<ScodeConfig>),
    /// 退出应用
    Exit,
    /// 无输出
    None,
}
```

```rust
// crates/scode-cmd/src/parser.rs

// ──────────────────────────────────────────
// 解析结果
// ──────────────────────────────────────────

/// 命令解析结果
///
/// 从用户输入中提取的命令名和参数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCommand {
    /// 命令名（已转小写，不含 `/` 前缀）
    pub name: String,
    /// 参数字符串（命令名之后的内容，已 trim）
    pub args: String,
}
```

## 函数签名

```rust
// crates/scode-cmd/src/parser.rs

/// 判断输入是否为命令格式（以 `/` 开头）
///
/// 不验证命令是否存在，只判断格式。
pub fn is_command(input: &str) -> bool;

/// 解析命令输入
///
/// 从以 `/` 开头的输入中提取命令名和参数。
///
/// # 解析规则
/// - 输入必须以 `/` 开头
/// - `/command arg1 arg2` → name=`"command"`, args=`"arg1 arg2"`
/// - `/command` → name=`"command"`, args=`""`
/// - `/` 或 `/ ` → 返回 `None`（无效命令）
/// - 命令名转小写存储
/// - 参数部分保留原始大小写，首尾 trim
///
/// # Returns
/// `Some(ParsedCommand)` 如果解析成功，`None` 如果格式无效。
pub fn parse_command_input(input: &str) -> Option<ParsedCommand>;
```

```rust
// crates/scode-cmd/src/registry.rs

use std::collections::HashMap;
use crate::types::{CommandDef, CommandContext, CommandResult};
use scode_core::Result;

/// 命令注册表
///
/// 管理所有已注册的 slash 命令。
/// 命令名以小写存储，查找时自动转小写（大小写不敏感）。
pub struct CommandRegistry {
    /// 以小写命令名为 key 的命令定义表
    commands: HashMap<String, CommandDef>,
}

impl CommandRegistry {
    /// 创建空的注册表
    pub fn new() -> Self;

    /// 注册一个命令
    ///
    /// 命令名自动转小写存储。
    /// 如果同名命令已注册，新注册会覆盖旧命令。
    pub fn register(&mut self, def: CommandDef);

    /// 解析并执行命令
    ///
    /// 从输入文本中解析命令，查找注册表，调用 handler。
    ///
    /// # Errors
    /// - 输入不是命令格式 → `ScodeError::PluginError`
    /// - 命令未注册 → `ScodeError::PluginError`（含可用命令提示）
    /// - handler 执行失败 → 透传 handler 的错误
    pub fn execute(&self, input: &str, ctx: &mut CommandContext) -> Result<CommandResult>;

    /// 按名称查找命令定义
    ///
    /// 名称大小写不敏感。
    pub fn get(&self, name: &str) -> Option<&CommandDef>;

    /// 列出所有已注册命令
    ///
    /// 返回按命令名字母序排列的引用列表。
    pub fn list(&self) -> Vec<&CommandDef>;

    /// 返回已注册命令数量
    pub fn len(&self) -> usize;

    /// 是否为空
    pub fn is_empty(&self) -> bool;
}
```

## 实现步骤

### 步骤 1: 修改 crates/scode-cmd/Cargo.toml

- 文件: `crates/scode-cmd/Cargo.toml`
- 操作: 设置依赖

```toml
[package]
name = "scode-cmd"
version.workspace = true
edition.workspace = true

[dependencies]
scode-core.workspace = true
scode-config.workspace = true
scode-tui.workspace = true
tracing.workspace = true

[dev-dependencies]
tokio = { workspace = true, features = ["macros", "rt-multi-thread"] }
```

### 步骤 2: 新建 types.rs

- 文件: `crates/scode-cmd/src/types.rs`
- 操作: 新建

```rust
// crates/scode-cmd/src/types.rs

use scode_config::ScodeConfig;
use scode_core::Result;
use scode_core::bus::MessageBus;
use scode_tui::AppMode;

// ──────────────────────────────────────────
// 命令处理 trait
// ──────────────────────────────────────────

/// 命令处理器 trait
///
/// 每个 slash 命令需实现此 trait。
/// `execute` 接收参数字符串和命令上下文，返回命令结果。
pub trait CommandHandler: Send + Sync {
    /// 执行命令
    ///
    /// # Arguments
    /// - `args`: 命令参数（`/command` 之后的文本，已 trim）
    /// - `ctx`: 命令执行上下文
    fn execute(&self, args: &str, ctx: &mut CommandContext) -> Result<CommandResult>;
}

// ──────────────────────────────────────────
// 命令上下文
// ──────────────────────────────────────────

/// 传给 handler 的执行环境
///
/// 包含命令执行所需的全局资源引用。
/// 后续 spec 可扩展字段。
pub struct CommandContext<'a> {
    /// 应用配置
    pub config: &'a ScodeConfig,
    /// 消息总线
    pub bus: &'a MessageBus,
}

// ──────────────────────────────────────────
// 命令定义
// ──────────────────────────────────────────

/// 单个 slash 命令的定义
///
/// 包含命令元数据和处理器。
/// `name` 不含 `/` 前缀（如 `"help"` 而非 `"/help"`）。
pub struct CommandDef {
    /// 命令名（不含 `/`，如 `"help"`）
    pub name: String,
    /// 命令简介（如 `"显示帮助"`）
    pub description: String,
    /// 使用方式（如 `"/help [command]"`）
    pub usage: String,
    /// 命令处理器
    pub handler: Box<dyn CommandHandler>,
}

impl std::fmt::Debug for CommandDef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommandDef")
            .field("name", &self.name)
            .field("description", &self.description)
            .field("usage", &self.usage)
            .finish()
    }
}

// ──────────────────────────────────────────
// 命令结果
// ──────────────────────────────────────────

/// 命令执行后的结果
///
/// 决定 TUI 如何响应命令：显示消息、切换模式、退出等。
#[derive(Debug, Clone, PartialEq)]
pub enum CommandResult {
    /// 显示一条消息
    Message(String),
    /// 显示多条消息
    Messages(Vec<String>),
    /// 清屏
    ClearScreen,
    /// 切换应用模式
    SwitchMode(AppMode),
    /// 更新配置（用新配置替换当前配置）
    UpdateConfig(Box<ScodeConfig>),
    /// 退出应用
    Exit,
    /// 无输出
    None,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_command_result_variants() {
        // 确保所有变体可构造
        let _ = CommandResult::Message("hello".to_string());
        let _ = CommandResult::Messages(vec!["a".to_string(), "b".to_string()]);
        let _ = CommandResult::ClearScreen;
        let _ = CommandResult::SwitchMode(AppMode::Help);
        let _ = CommandResult::Exit;
        let _ = CommandResult::None;
    }

    #[test]
    fn test_command_result_eq() {
        assert_eq!(
            CommandResult::Message("hi".to_string()),
            CommandResult::Message("hi".to_string())
        );
        assert_ne!(CommandResult::Exit, CommandResult::None);
        assert_eq!(CommandResult::ClearScreen, CommandResult::ClearScreen);
    }

    #[test]
    fn test_command_result_debug() {
        let result = CommandResult::Message("test".to_string());
        let debug_str = format!("{:?}", result);
        assert!(debug_str.contains("Message"));
    }

    #[test]
    fn test_command_def_debug() {
        struct NoopHandler;
        impl CommandHandler for NoopHandler {
            fn execute(&self, _args: &str, _ctx: &mut CommandContext) -> Result<CommandResult> {
                Ok(CommandResult::None)
            }
        }

        let def = CommandDef {
            name: "test".to_string(),
            description: "test command".to_string(),
            usage: "/test".to_string(),
            handler: Box::new(NoopHandler),
        };

        let debug_str = format!("{:?}", def);
        assert!(debug_str.contains("test"));
        assert!(debug_str.contains("CommandDef"));
    }
}
```

### 步骤 3: 新建 parser.rs

- 文件: `crates/scode-cmd/src/parser.rs`
- 操作: 新建

```rust
// crates/scode-cmd/src/parser.rs

// ──────────────────────────────────────────
// 解析结果
// ──────────────────────────────────────────

/// 命令解析结果
///
/// 从用户输入中提取的命令名和参数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCommand {
    /// 命令名（已转小写，不含 `/` 前缀）
    pub name: String,
    /// 参数字符串（命令名之后的内容，已 trim）
    pub args: String,
}

// ──────────────────────────────────────────
// 解析函数
// ──────────────────────────────────────────

/// 判断输入是否为命令格式（以 `/` 开头）
///
/// 不验证命令是否存在，只判断格式。
/// 空字符串和纯空白返回 false。
pub fn is_command(input: &str) -> bool {
    input.trim_start().starts_with('/')
}

/// 解析命令输入
///
/// 从以 `/` 开头的输入中提取命令名和参数。
///
/// # 解析规则
/// - 输入先 trim 首尾空白
/// - 输入必须以 `/` 开头
/// - `/command arg1 arg2` → name=`"command"`, args=`"arg1 arg2"`
/// - `/command` → name=`"command"`, args=`""`
/// - `/` 或 `/ ` → 返回 `None`（无效命令：`/` 后无命令名）
/// - 命令名转小写存储
/// - 参数部分保留原始大小写，首尾 trim
///
/// # Returns
/// `Some(ParsedCommand)` 如果解析成功，`None` 如果格式无效。
///
/// # Examples
/// ```
/// use scode_cmd::parser::parse_command_input;
///
/// let cmd = parse_command_input("/help topic").unwrap();
/// assert_eq!(cmd.name, "help");
/// assert_eq!(cmd.args, "topic");
///
/// let cmd = parse_command_input("/QUIT").unwrap();
/// assert_eq!(cmd.name, "quit");
/// assert_eq!(cmd.args, "");
///
/// assert!(parse_command_input("/").is_none());
/// assert!(parse_command_input("hello").is_none());
/// ```
pub fn parse_command_input(input: &str) -> Option<ParsedCommand> {
    let trimmed = input.trim();

    // 必须以 `/` 开头
    if !trimmed.starts_with('/') {
        return None;
    }

    // 去掉 `/` 前缀
    let after_slash = &trimmed[1..];

    // `/` 后为空或纯空白 → 无效
    if after_slash.is_empty() || after_slash.trim().is_empty() {
        return None;
    }

    // 按第一个空白字符拆分命令名和参数
    let (name, args) = match after_slash.find(char::is_whitespace) {
        Some(pos) => {
            let name = &after_slash[..pos];
            let args = after_slash[pos..].trim();
            (name, args)
        }
        None => {
            // 没有空白字符，整个都是命令名
            (after_slash.trim(), "")
        }
    };

    Some(ParsedCommand {
        name: name.to_lowercase(),
        args: args.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── is_command 测试 ──

    #[test]
    fn test_is_command_with_slash() {
        assert!(is_command("/help"));
        assert!(is_command("/quit"));
        assert!(is_command("/help topic"));
    }

    #[test]
    fn test_is_command_with_leading_whitespace() {
        assert!(is_command("  /help"));
        assert!(is_command("\t/quit"));
    }

    #[test]
    fn test_is_command_without_slash() {
        assert!(!is_command("help"));
        assert!(!is_command("hello world"));
    }

    #[test]
    fn test_is_command_empty() {
        assert!(!is_command(""));
        assert!(!is_command("   "));
    }

    #[test]
    fn test_is_command_slash_only() {
        assert!(is_command("/"));
    }

    // ── parse_command_input 基本解析 ──

    #[test]
    fn test_parse_simple_command() {
        let result = parse_command_input("/help").unwrap();
        assert_eq!(result.name, "help");
        assert_eq!(result.args, "");
    }

    #[test]
    fn test_parse_command_with_args() {
        let result = parse_command_input("/help topic").unwrap();
        assert_eq!(result.name, "help");
        assert_eq!(result.args, "topic");
    }

    #[test]
    fn test_parse_command_with_multiple_args() {
        let result = parse_command_input("/config set key value").unwrap();
        assert_eq!(result.name, "config");
        assert_eq!(result.args, "set key value");
    }

    // ── 大小写不敏感 ──

    #[test]
    fn test_parse_command_case_insensitive() {
        let result = parse_command_input("/HELP").unwrap();
        assert_eq!(result.name, "help");
    }

    #[test]
    fn test_parse_command_mixed_case() {
        let result = parse_command_input("/HeLp ToPiC").unwrap();
        assert_eq!(result.name, "help");
        // 参数保留原始大小写
        assert_eq!(result.args, "ToPiC");
    }

    // ── 无效输入 ──

    #[test]
    fn test_parse_slash_only() {
        assert!(parse_command_input("/").is_none());
    }

    #[test]
    fn test_parse_slash_with_space() {
        assert!(parse_command_input("/ ").is_none());
    }

    #[test]
    fn test_parse_slash_with_multiple_spaces() {
        assert!(parse_command_input("/   ").is_none());
    }

    #[test]
    fn test_parse_not_a_command() {
        assert!(parse_command_input("hello").is_none());
    }

    #[test]
    fn test_parse_empty_string() {
        assert!(parse_command_input("").is_none());
    }

    #[test]
    fn test_parse_whitespace_only() {
        assert!(parse_command_input("   ").is_none());
    }

    // ── 空白处理 ──

    #[test]
    fn test_parse_leading_whitespace() {
        let result = parse_command_input("  /help").unwrap();
        assert_eq!(result.name, "help");
    }

    #[test]
    fn test_parse_trailing_whitespace() {
        let result = parse_command_input("/help  ").unwrap();
        assert_eq!(result.name, "help");
        assert_eq!(result.args, "");
    }

    #[test]
    fn test_parse_args_trimmed() {
        let result = parse_command_input("/help   topic  ").unwrap();
        assert_eq!(result.name, "help");
        assert_eq!(result.args, "topic");
    }

    // ── 边界情况 ──

    #[test]
    fn test_parse_single_char_command() {
        let result = parse_command_input("/q").unwrap();
        assert_eq!(result.name, "q");
        assert_eq!(result.args, "");
    }

    #[test]
    fn test_parse_command_with_numbers() {
        let result = parse_command_input("/test123 abc").unwrap();
        assert_eq!(result.name, "test123");
        assert_eq!(result.args, "abc");
    }

    #[test]
    fn test_parse_command_with_hyphens() {
        let result = parse_command_input("/set-model gpt-4").unwrap();
        assert_eq!(result.name, "set-model");
        assert_eq!(result.args, "gpt-4");
    }

    #[test]
    fn test_parsed_command_debug() {
        let cmd = ParsedCommand {
            name: "help".to_string(),
            args: "".to_string(),
        };
        let debug_str = format!("{:?}", cmd);
        assert!(debug_str.contains("ParsedCommand"));
        assert!(debug_str.contains("help"));
    }

    #[test]
    fn test_parsed_command_clone() {
        let cmd = ParsedCommand {
            name: "help".to_string(),
            args: "topic".to_string(),
        };
        let cloned = cmd.clone();
        assert_eq!(cmd, cloned);
    }
}
```

### 步骤 4: 新建 registry.rs

- 文件: `crates/scode-cmd/src/registry.rs`
- 操作: 新建

```rust
// crates/scode-cmd/src/registry.rs

use std::collections::HashMap;

use tracing::{debug, warn};

use scode_core::Result;
use scode_core::ScodeError;

use crate::parser::parse_command_input;
use crate::types::{CommandContext, CommandDef, CommandResult};

// ──────────────────────────────────────────
// 命令注册表
// ──────────────────────────────────────────

/// 命令注册表
///
/// 管理所有已注册的 slash 命令。
/// 命令名以小写存储，查找时自动转小写（大小写不敏感）。
pub struct CommandRegistry {
    /// 以小写命令名为 key 的命令定义表
    commands: HashMap<String, CommandDef>,
}

impl CommandRegistry {
    /// 创建空的注册表
    pub fn new() -> Self {
        Self {
            commands: HashMap::new(),
        }
    }

    /// 注册一个命令
    ///
    /// 命令名自动转小写存储。
    /// 如果同名命令已注册，新注册会覆盖旧命令，并记录 warn 日志。
    pub fn register(&mut self, def: CommandDef) {
        let name = def.name.to_lowercase();
        if self.commands.contains_key(&name) {
            warn!(command = %name, "overwriting existing command registration");
        }
        debug!(command = %name, description = %def.description, "command registered");
        self.commands.insert(name, def);
    }

    /// 解析并执行命令
    ///
    /// 从输入文本中解析命令，查找注册表，调用 handler。
    ///
    /// # Errors
    /// - 输入不是命令格式 → `ScodeError::PluginError`
    /// - 命令未注册 → `ScodeError::PluginError`（含可用命令提示）
    /// - handler 执行失败 → 透传 handler 的错误
    pub fn execute(&self, input: &str, ctx: &mut CommandContext) -> Result<CommandResult> {
        let parsed = parse_command_input(input).ok_or_else(|| ScodeError::PluginError {
            plugin: "command".to_string(),
            message: format!("invalid command format: {}", input),
            source: None,
        })?;

        let def = self.commands.get(&parsed.name).ok_or_else(|| {
            let available: Vec<&str> = self.commands.keys().map(|s| s.as_str()).collect();
            ScodeError::PluginError {
                plugin: "command".to_string(),
                message: format!(
                    "unknown command: /{}. Available commands: {}",
                    parsed.name,
                    if available.is_empty() {
                        "(none)".to_string()
                    } else {
                        available.join(", ")
                    }
                ),
                source: None,
            }
        })?;

        debug!(command = %parsed.name, args = %parsed.args, "executing command");
        def.handler.execute(&parsed.args, ctx)
    }

    /// 按名称查找命令定义
    ///
    /// 名称大小写不敏感。
    pub fn get(&self, name: &str) -> Option<&CommandDef> {
        self.commands.get(&name.to_lowercase())
    }

    /// 列出所有已注册命令
    ///
    /// 返回按命令名字母序排列的引用列表。
    pub fn list(&self) -> Vec<&CommandDef> {
        let mut defs: Vec<&CommandDef> = self.commands.values().collect();
        defs.sort_by_key(|d| &d.name);
        defs
    }

    /// 返回已注册命令数量
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    /// 是否为空
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }
}

impl Default for CommandRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for CommandRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommandRegistry")
            .field("command_count", &self.commands.len())
            .field(
                "commands",
                &self.commands.keys().collect::<Vec<_>>(),
            )
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scode_config::ScodeConfig;
    use scode_core::bus::MessageBus;

    use crate::types::CommandHandler;

    // ── 测试用 Handler ──

    /// 总是返回 Message 的测试 handler
    struct EchoHandler;

    impl CommandHandler for EchoHandler {
        fn execute(&self, args: &str, _ctx: &mut CommandContext) -> Result<CommandResult> {
            Ok(CommandResult::Message(format!("echo: {}", args)))
        }
    }

    /// 总是返回 Exit 的测试 handler
    struct ExitHandler;

    impl CommandHandler for ExitHandler {
        fn execute(&self, _args: &str, _ctx: &mut CommandContext) -> Result<CommandResult> {
            Ok(CommandResult::Exit)
        }
    }

    /// 总是返回错误的测试 handler
    struct FailHandler;

    impl CommandHandler for FailHandler {
        fn execute(&self, _args: &str, _ctx: &mut CommandContext) -> Result<CommandResult> {
            Err(ScodeError::PluginError {
                plugin: "test".to_string(),
                message: "intentional failure".to_string(),
                source: None,
            })
        }
    }

    /// 创建测试用 CommandDef
    fn make_command(name: &str, handler: Box<dyn CommandHandler>) -> CommandDef {
        CommandDef {
            name: name.to_string(),
            description: format!("{} command", name),
            usage: format!("/{}", name),
            handler,
        }
    }

    /// 创建测试用 CommandContext
    fn make_context(config: &ScodeConfig, bus: &MessageBus) -> CommandContext<'_> {
        CommandContext { config, bus }
    }

    // ── 注册测试 ──

    #[test]
    fn test_new_registry_is_empty() {
        let registry = CommandRegistry::new();
        assert!(registry.is_empty());
        assert_eq!(registry.len(), 0);
    }

    #[test]
    fn test_register_command() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("help", Box::new(EchoHandler)));

        assert_eq!(registry.len(), 1);
        assert!(!registry.is_empty());
    }

    #[test]
    fn test_register_multiple_commands() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("help", Box::new(EchoHandler)));
        registry.register(make_command("quit", Box::new(ExitHandler)));
        registry.register(make_command("clear", Box::new(EchoHandler)));

        assert_eq!(registry.len(), 3);
    }

    #[test]
    fn test_register_overwrites_existing() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("help", Box::new(EchoHandler)));
        registry.register(make_command("help", Box::new(ExitHandler)));

        // 仍然只有 1 个命令
        assert_eq!(registry.len(), 1);

        // 新的 handler 应该返回 Exit
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_context(&config, &bus);
        let result = registry.execute("/help", &mut ctx).unwrap();
        assert_eq!(result, CommandResult::Exit);
    }

    #[test]
    fn test_register_name_lowercased() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("HELP", Box::new(EchoHandler)));

        // 用小写查找应该找到
        assert!(registry.get("help").is_some());
        // 用原始大写也应该找到（get 内部转小写）
        assert!(registry.get("HELP").is_some());
    }

    // ── 查找测试 ──

    #[test]
    fn test_get_existing_command() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("help", Box::new(EchoHandler)));

        let def = registry.get("help").unwrap();
        assert_eq!(def.name, "help");
    }

    #[test]
    fn test_get_case_insensitive() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("help", Box::new(EchoHandler)));

        assert!(registry.get("HELP").is_some());
        assert!(registry.get("Help").is_some());
        assert!(registry.get("hElP").is_some());
    }

    #[test]
    fn test_get_nonexistent() {
        let registry = CommandRegistry::new();
        assert!(registry.get("help").is_none());
    }

    // ── 列表测试 ──

    #[test]
    fn test_list_empty() {
        let registry = CommandRegistry::new();
        assert!(registry.list().is_empty());
    }

    #[test]
    fn test_list_sorted() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("quit", Box::new(ExitHandler)));
        registry.register(make_command("help", Box::new(EchoHandler)));
        registry.register(make_command("clear", Box::new(EchoHandler)));

        let list = registry.list();
        let names: Vec<&str> = list.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, vec!["clear", "help", "quit"]);
    }

    // ── 执行测试 ──

    #[test]
    fn test_execute_simple_command() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("echo", Box::new(EchoHandler)));

        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_context(&config, &bus);

        let result = registry.execute("/echo hello", &mut ctx).unwrap();
        assert_eq!(result, CommandResult::Message("echo: hello".to_string()));
    }

    #[test]
    fn test_execute_no_args() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("echo", Box::new(EchoHandler)));

        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_context(&config, &bus);

        let result = registry.execute("/echo", &mut ctx).unwrap();
        assert_eq!(result, CommandResult::Message("echo: ".to_string()));
    }

    #[test]
    fn test_execute_case_insensitive() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("echo", Box::new(EchoHandler)));

        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_context(&config, &bus);

        let result = registry.execute("/ECHO test", &mut ctx).unwrap();
        assert_eq!(result, CommandResult::Message("echo: test".to_string()));
    }

    #[test]
    fn test_execute_exit_command() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("quit", Box::new(ExitHandler)));

        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_context(&config, &bus);

        let result = registry.execute("/quit", &mut ctx).unwrap();
        assert_eq!(result, CommandResult::Exit);
    }

    // ── 错误情况测试 ──

    #[test]
    fn test_execute_unknown_command() {
        let registry = CommandRegistry::new();

        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_context(&config, &bus);

        let err = registry.execute("/unknown", &mut ctx).unwrap_err();
        let err_msg = err.to_string();
        assert!(err_msg.contains("unknown command"));
        assert!(err_msg.contains("unknown"));
    }

    #[test]
    fn test_execute_invalid_format() {
        let registry = CommandRegistry::new();

        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_context(&config, &bus);

        let err = registry.execute("not a command", &mut ctx).unwrap_err();
        let err_msg = err.to_string();
        assert!(err_msg.contains("invalid command format"));
    }

    #[test]
    fn test_execute_slash_only() {
        let registry = CommandRegistry::new();

        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_context(&config, &bus);

        let err = registry.execute("/", &mut ctx).unwrap_err();
        let err_msg = err.to_string();
        assert!(err_msg.contains("invalid command format"));
    }

    #[test]
    fn test_execute_empty_input() {
        let registry = CommandRegistry::new();

        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_context(&config, &bus);

        let err = registry.execute("", &mut ctx).unwrap_err();
        let err_msg = err.to_string();
        assert!(err_msg.contains("invalid command format"));
    }

    #[test]
    fn test_execute_handler_error_propagates() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("fail", Box::new(FailHandler)));

        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_context(&config, &bus);

        let err = registry.execute("/fail", &mut ctx).unwrap_err();
        let err_msg = err.to_string();
        assert!(err_msg.contains("intentional failure"));
    }

    #[test]
    fn test_execute_unknown_shows_available() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("help", Box::new(EchoHandler)));
        registry.register(make_command("quit", Box::new(ExitHandler)));

        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_context(&config, &bus);

        let err = registry.execute("/xyz", &mut ctx).unwrap_err();
        let err_msg = err.to_string();
        assert!(err_msg.contains("unknown command"));
        // 应该提示可用命令
        assert!(err_msg.contains("help") || err_msg.contains("quit"));
    }

    // ── Debug 和 Default 测试 ──

    #[test]
    fn test_registry_debug() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("help", Box::new(EchoHandler)));

        let debug_str = format!("{:?}", registry);
        assert!(debug_str.contains("CommandRegistry"));
        assert!(debug_str.contains("1"));
    }

    #[test]
    fn test_registry_default() {
        let registry = CommandRegistry::default();
        assert!(registry.is_empty());
    }

    // ── Send + Sync 编译期验证 ──

    #[test]
    fn test_command_handler_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        // CommandHandler 的实现者需满足 Send + Sync
        assert_send_sync::<EchoHandler>();
        assert_send_sync::<ExitHandler>();
    }
}
```

### 步骤 5: 修改 lib.rs 导出模块

- 文件: `crates/scode-cmd/src/lib.rs`
- 操作: 替换为以下内容

```rust
// crates/scode-cmd/src/lib.rs

pub mod parser;
pub mod registry;
pub mod types;

pub use parser::{ParsedCommand, is_command, parse_command_input};
pub use registry::CommandRegistry;
pub use types::{CommandContext, CommandDef, CommandHandler, CommandResult};
```

- 预期结果: `cargo check -p scode-cmd` 通过

## 测试用例

测试代码已内嵌在各步骤的 `#[cfg(test)] mod tests` 中。运行：

```bash
cargo test -p scode-cmd

# 预期输出（约 40 个测试全部通过）：
# test parser::tests::test_is_command_empty ... ok
# test parser::tests::test_is_command_slash_only ... ok
# test parser::tests::test_is_command_with_leading_whitespace ... ok
# test parser::tests::test_is_command_with_slash ... ok
# test parser::tests::test_is_command_without_slash ... ok
# test parser::tests::test_parse_args_trimmed ... ok
# test parser::tests::test_parse_command_case_insensitive ... ok
# test parser::tests::test_parse_command_mixed_case ... ok
# test parser::tests::test_parse_command_with_args ... ok
# test parser::tests::test_parse_command_with_hyphens ... ok
# test parser::tests::test_parse_command_with_multiple_args ... ok
# test parser::tests::test_parse_command_with_numbers ... ok
# test parser::tests::test_parse_empty_string ... ok
# test parser::tests::test_parse_leading_whitespace ... ok
# test parser::tests::test_parse_not_a_command ... ok
# test parser::tests::test_parse_simple_command ... ok
# test parser::tests::test_parse_single_char_command ... ok
# test parser::tests::test_parse_slash_only ... ok
# test parser::tests::test_parse_slash_with_multiple_spaces ... ok
# test parser::tests::test_parse_slash_with_space ... ok
# test parser::tests::test_parse_trailing_whitespace ... ok
# test parser::tests::test_parse_whitespace_only ... ok
# test parser::tests::test_parsed_command_clone ... ok
# test parser::tests::test_parsed_command_debug ... ok
# test registry::tests::test_command_handler_send_sync ... ok
# test registry::tests::test_execute_case_insensitive ... ok
# test registry::tests::test_execute_empty_input ... ok
# test registry::tests::test_execute_exit_command ... ok
# test registry::tests::test_execute_handler_error_propagates ... ok
# test registry::tests::test_execute_invalid_format ... ok
# test registry::tests::test_execute_no_args ... ok
# test registry::tests::test_execute_simple_command ... ok
# test registry::tests::test_execute_slash_only ... ok
# test registry::tests::test_execute_unknown_command ... ok
# test registry::tests::test_execute_unknown_shows_available ... ok
# test registry::tests::test_get_case_insensitive ... ok
# test registry::tests::test_get_existing_command ... ok
# test registry::tests::test_get_nonexistent ... ok
# test registry::tests::test_list_empty ... ok
# test registry::tests::test_list_sorted ... ok
# test registry::tests::test_new_registry_is_empty ... ok
# test registry::tests::test_register_command ... ok
# test registry::tests::test_register_multiple_commands ... ok
# test registry::tests::test_register_name_lowercased ... ok
# test registry::tests::test_register_overwrites_existing ... ok
# test registry::tests::test_registry_debug ... ok
# test registry::tests::test_registry_default ... ok
# test types::tests::test_command_def_debug ... ok
# test types::tests::test_command_result_debug ... ok
# test types::tests::test_command_result_eq ... ok
# test types::tests::test_command_result_variants ... ok
#
# test result: ok. 51 passed; 0 failed; 0 ignored
```

## 验收标准

```bash
# 1. 编译通过
cargo check -p scode-cmd

# 2. 所有测试通过
cargo test -p scode-cmd
# test result: ok. 51 passed; 0 failed; 0 ignored

# 3. Clippy 无警告
cargo clippy -p scode-cmd -- -D warnings

# 4. Send + Sync 编译期验证
# test_command_handler_send_sync 测试通过即可证明
```

## 边界与异常

| 场景 | 处理方式 |
|------|----------|
| 输入不以 `/` 开头 | `execute` 返回 `ScodeError::PluginError`（invalid command format） |
| 输入为 `/` 或 `/ ` | `execute` 返回 `ScodeError::PluginError`（invalid command format） |
| 输入为空字符串 | `execute` 返回 `ScodeError::PluginError`（invalid command format） |
| 未知命令 | `execute` 返回 `ScodeError::PluginError`，消息中列出可用命令 |
| 重复注册同名命令 | 新命令覆盖旧命令，记录 warn 日志 |
| 命令名含特殊字符（`-`, `_`, 数字） | 正常解析，命令名只在第一个空白处分割 |
| 参数含多个空格 | 参数字符串首尾 trim，内部空格保留 |
| handler 返回错误 | 错误透传给调用方 |
| 注册表为空时执行 | 返回 unknown command 错误，提示 `(none)` |
| Unicode 命令名 | 正常工作，`to_lowercase()` 支持 Unicode |

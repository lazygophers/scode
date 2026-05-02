// crates/scode-cmd/src/types.rs

use scode_config::ScodeConfig;
use scode_core::bus::MessageBus;
use scode_core::Result;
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

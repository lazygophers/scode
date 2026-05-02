//! /exit 命令：退出应用

use scode_core::Result;

use crate::types::{CommandContext, CommandHandler, CommandResult};

/// /exit 命令处理器
///
/// 返回 `CommandResult::Exit`，由 TUI 事件循环处理退出逻辑。
pub struct ExitCommand;

impl CommandHandler for ExitCommand {
    fn execute(&self, _args: &str, _ctx: &mut CommandContext) -> Result<CommandResult> {
        Ok(CommandResult::Exit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scode_config::ScodeConfig;
    use scode_core::bus::MessageBus;

    fn make_ctx<'a>(config: &'a ScodeConfig, bus: &'a MessageBus) -> CommandContext<'a> {
        CommandContext { config, bus }
    }

    #[test]
    fn test_exit() {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = ExitCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        assert_eq!(result, CommandResult::Exit);
    }

    #[test]
    fn test_exit_ignores_args() {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = ExitCommand;
        let result = cmd.execute("some random args", &mut ctx).unwrap();
        assert_eq!(result, CommandResult::Exit);
    }
}

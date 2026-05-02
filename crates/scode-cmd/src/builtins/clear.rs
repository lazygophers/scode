//! /clear 命令：清空对话

use scode_core::Result;

use crate::types::{CommandContext, CommandHandler, CommandResult};

/// /clear 命令处理器
///
/// 返回 `CommandResult::ClearScreen`，由 TUI 层清空消息流。
pub struct ClearCommand;

impl CommandHandler for ClearCommand {
    fn execute(&self, _args: &str, _ctx: &mut CommandContext) -> Result<CommandResult> {
        Ok(CommandResult::ClearScreen)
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
    fn test_clear() {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = ClearCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        assert_eq!(result, CommandResult::ClearScreen);
    }
}

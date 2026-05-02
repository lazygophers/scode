//! /config 命令：打开设置页面

use scode_core::Result;
use scode_tui::app::AppMode;

use crate::types::{CommandContext, CommandHandler, CommandResult};

/// /config 命令处理器
///
/// 返回 `CommandResult::SwitchMode(Settings)`，由 TUI 层切换到设置页面。
pub struct ConfigCommand;

impl CommandHandler for ConfigCommand {
    fn execute(&self, _args: &str, _ctx: &mut CommandContext) -> Result<CommandResult> {
        Ok(CommandResult::SwitchMode(AppMode::Settings))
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
    fn test_config() {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = ConfigCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        assert_eq!(result, CommandResult::SwitchMode(AppMode::Settings));
    }
}

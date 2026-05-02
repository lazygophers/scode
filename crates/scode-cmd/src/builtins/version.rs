//! /version 命令：显示版本号

use scode_core::Result;

use crate::types::{CommandContext, CommandHandler, CommandResult};

/// /version 命令处理器
///
/// 显示 scode 版本号。版本号通过 `env!("SCODE_VERSION")` 在编译时注入。
pub struct VersionCommand;

impl CommandHandler for VersionCommand {
    fn execute(&self, _args: &str, _ctx: &mut CommandContext) -> Result<CommandResult> {
        let version = env!("SCODE_VERSION");
        let msg = format!("scode v{}", version);
        Ok(CommandResult::Message(msg))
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
    fn test_version() {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = VersionCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        match result {
            CommandResult::Message(msg) => {
                assert!(msg.contains("scode v"));
            }
            other => panic!("expected Message, got {:?}", other),
        }
    }
}

//! /plugins 命令：列出已加载的插件

use scode_core::Result;

use crate::types::{CommandContext, CommandHandler, CommandResult};

/// /plugins 命令处理器
///
/// 列出所有已加载的插件名称和状态。
/// 当前从配置中读取插件信息（后续可从插件注册表获取运行时状态）。
pub struct PluginsCommand;

impl CommandHandler for PluginsCommand {
    fn execute(&self, _args: &str, ctx: &mut CommandContext) -> Result<CommandResult> {
        let mut lines = vec!["Loaded plugins:".to_string()];

        // 从配置中获取已启用的插件
        let plugins = &ctx.config.plugins;

        if plugins.enabled.is_empty() {
            lines.push("  (no plugins enabled)".to_string());
        } else {
            for plugin_name in &plugins.enabled {
                lines.push(format!("  - {}", plugin_name));
            }
        }

        Ok(CommandResult::Messages(lines))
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
    fn test_plugins() {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = PluginsCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        match result {
            CommandResult::Messages(lines) => {
                assert!(!lines.is_empty());
                assert!(lines[0].contains("plugins"));
            }
            other => panic!("expected Messages, got {:?}", other),
        }
    }

    #[test]
    fn test_plugins_shows_enabled() {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = PluginsCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        match result {
            CommandResult::Messages(lines) => {
                // 默认配置有两个插件
                let joined = lines.join("\n");
                assert!(
                    joined.contains("provider-anthropic") || joined.contains("renderer-markdown")
                );
            }
            other => panic!("expected Messages, got {:?}", other),
        }
    }
}

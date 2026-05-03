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
    use scode_config::{PluginConfig, ScodeConfig};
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

    #[test]
    fn test_plugins_with_empty_list() {
        let mut config = ScodeConfig::default();
        config.plugins.enabled = vec![];
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = PluginsCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        match result {
            CommandResult::Messages(lines) => {
                assert!(lines[0].contains("Loaded plugins"));
                assert!(lines.join("\n").contains("no plugins enabled"));
            }
            other => panic!("expected Messages, got {:?}", other),
        }
    }

    #[test]
    fn test_plugins_with_multiple_plugins() {
        let mut config = ScodeConfig::default();
        config.plugins.enabled = vec![
            "plugin-one".to_string(),
            "plugin-two".to_string(),
            "plugin-three".to_string(),
        ];
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = PluginsCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        match result {
            CommandResult::Messages(lines) => {
                let joined = lines.join("\n");
                assert!(joined.contains("plugin-one"));
                assert!(joined.contains("plugin-two"));
                assert!(joined.contains("plugin-three"));
            }
            other => panic!("expected Messages, got {:?}", other),
        }
    }

    #[test]
    fn test_plugins_ignores_args() {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = PluginsCommand;
        // 参数应该被忽略
        let result = cmd.execute("arg1 arg2", &mut ctx).unwrap();
        match result {
            CommandResult::Messages(lines) => {
                assert!(!lines.is_empty());
            }
            other => panic!("expected Messages, got {:?}", other),
        }
    }

    #[test]
    fn test_plugins_output_format() {
        let mut config = ScodeConfig::default();
        config.plugins.enabled = vec!["test-plugin".to_string()];
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = PluginsCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        match result {
            CommandResult::Messages(lines) => {
                // 第一行应该是标题
                assert!(lines[0].starts_with("Loaded plugins"));
                // 插件行应该有缩进
                assert!(lines[1].starts_with("  -"));
            }
            other => panic!("expected Messages, got {:?}", other),
        }
    }

    #[test]
    fn test_plugins_command_handler_trait() {
        // 验证 PluginsCommand 实现了 CommandHandler trait
        fn _assert_handler<H: CommandHandler>(_handler: H) {}
        _assert_handler(PluginsCommand);
    }
}

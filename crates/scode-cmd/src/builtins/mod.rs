//! 内置 slash 命令
//!
//! 提供 8 个默认命令的 handler 实现和一次性注册函数。

pub mod clear;
pub mod config;
pub mod exit;
pub mod help;
pub mod lang;
pub mod model;
pub mod plugins;
pub mod version;

use crate::registry::CommandRegistry;
use crate::types::CommandDef;

use self::clear::ClearCommand;
use self::config::ConfigCommand;
use self::exit::ExitCommand;
use self::help::HelpCommand;
use self::lang::LangCommand;
use self::model::ModelCommand;
use self::plugins::PluginsCommand;
use self::version::VersionCommand;

/// 注册全部 8 个内置命令到 registry
///
/// 调用方在创建 `CommandRegistry` 后调用此函数完成内置命令初始化。
///
/// # Example
/// ```no_run
/// use scode_cmd::CommandRegistry;
/// use scode_cmd::register_builtin_commands;
///
/// let mut registry = CommandRegistry::new();
/// register_builtin_commands(&mut registry);
/// assert_eq!(registry.len(), 8);
/// ```
pub fn register_builtin_commands(registry: &mut CommandRegistry) {
    registry.register(CommandDef {
        name: "help".to_string(),
        description: "Show help information".to_string(),
        usage: "/help [command]".to_string(),
        handler: Box::new(HelpCommand),
    });

    registry.register(CommandDef {
        name: "exit".to_string(),
        description: "Exit scode".to_string(),
        usage: "/exit".to_string(),
        handler: Box::new(ExitCommand),
    });

    registry.register(CommandDef {
        name: "clear".to_string(),
        description: "Clear current conversation".to_string(),
        usage: "/clear".to_string(),
        handler: Box::new(ClearCommand),
    });

    registry.register(CommandDef {
        name: "model".to_string(),
        description: "View or switch model".to_string(),
        usage: "/model [model-name]".to_string(),
        handler: Box::new(ModelCommand),
    });

    registry.register(CommandDef {
        name: "config".to_string(),
        description: "Open settings".to_string(),
        usage: "/config".to_string(),
        handler: Box::new(ConfigCommand),
    });

    registry.register(CommandDef {
        name: "plugins".to_string(),
        description: "List loaded plugins".to_string(),
        usage: "/plugins".to_string(),
        handler: Box::new(PluginsCommand),
    });

    registry.register(CommandDef {
        name: "version".to_string(),
        description: "Show version".to_string(),
        usage: "/version".to_string(),
        handler: Box::new(VersionCommand),
    });

    registry.register(CommandDef {
        name: "lang".to_string(),
        description: "View or switch language".to_string(),
        usage: "/lang [locale]".to_string(),
        handler: Box::new(LangCommand),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{CommandContext, CommandHandler, CommandResult};
    use scode_config::ScodeConfig;
    use scode_core::bus::{BusEvent, MessageBus};
    use scode_tui::app::AppMode;

    fn make_ctx<'a>(config: &'a ScodeConfig, bus: &'a MessageBus) -> CommandContext<'a> {
        // 初始化 I18n（如果还未初始化）
        let _ = scode_i18n::I18n::init("en");
        CommandContext { config, bus }
    }

    // ── register_builtin_commands ──

    #[test]
    fn test_register_builtin_commands() {
        let mut registry = CommandRegistry::new();
        register_builtin_commands(&mut registry);
        assert_eq!(registry.len(), 8);
    }

    #[test]
    fn test_all_builtins_registered() {
        let mut registry = CommandRegistry::new();
        register_builtin_commands(&mut registry);

        let names = [
            "help", "exit", "clear", "model", "config", "plugins", "version", "lang",
        ];
        for name in &names {
            assert!(
                registry.get(name).is_some(),
                "command '{}' not registered",
                name
            );
        }
    }

    // ── /help 集成测试 ──

    #[test]
    fn test_help_no_args() {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = HelpCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        match result {
            CommandResult::Messages(lines) => {
                assert!(!lines.is_empty());
            }
            other => panic!("expected Messages, got {:?}", other),
        }
    }

    #[test]
    fn test_help_with_known_command() {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = HelpCommand;
        let result = cmd.execute("exit", &mut ctx).unwrap();
        match result {
            CommandResult::Messages(lines) => {
                let joined = lines.join("\n");
                assert!(joined.contains("exit"));
            }
            CommandResult::Message(_) => {}
            other => panic!("expected Messages or Message, got {:?}", other),
        }
    }

    #[test]
    fn test_help_with_unknown_command() {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = HelpCommand;
        let result = cmd.execute("nonexistent", &mut ctx).unwrap();
        match result {
            CommandResult::Message(msg) => {
                assert!(msg.contains("nonexistent"));
            }
            other => panic!("expected Message, got {:?}", other),
        }
    }

    #[test]
    fn test_help_strips_slash_prefix() {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = HelpCommand;
        let result = cmd.execute("/exit", &mut ctx).unwrap();
        match result {
            CommandResult::Messages(_) | CommandResult::Message(_) => {}
            other => panic!("expected Messages or Message, got {:?}", other),
        }
    }

    // ── /exit 集成测试 ──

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

    // ── /clear 集成测试 ──

    #[test]
    fn test_clear() {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = ClearCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        assert_eq!(result, CommandResult::ClearScreen);
    }

    // ── /model 集成测试 ──

    #[test]
    fn test_model_no_args_shows_current() {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = ModelCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        match result {
            CommandResult::Message(msg) => {
                assert!(msg.contains(&config.general.default_model));
            }
            other => panic!("expected Message, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_model_switch_publishes_event() {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let mut rx = bus.subscribe();

        let cmd = ModelCommand;
        let result = cmd.execute("claude-3-opus", &mut ctx).unwrap();
        match result {
            CommandResult::Message(msg) => {
                assert!(msg.contains("claude-3-opus"));
            }
            other => panic!("expected Message, got {:?}", other),
        }

        let event = rx.recv().await.unwrap();
        match event {
            BusEvent::ModelChanged { model_id } => {
                assert_eq!(model_id, "claude-3-opus");
            }
            other => panic!("expected ModelChanged, got {:?}", other),
        }
    }

    // ── /config 集成测试 ──

    #[test]
    fn test_config() {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = ConfigCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        assert_eq!(result, CommandResult::SwitchMode(AppMode::Settings));
    }

    // ── /plugins 集成测试 ──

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
                let joined = lines.join("\n");
                assert!(
                    joined.contains("provider-anthropic") || joined.contains("renderer-markdown")
                );
            }
            other => panic!("expected Messages, got {:?}", other),
        }
    }

    // ── /version 集成测试 ──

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

    // ── /lang 集成测试 ──

    #[test]
    fn test_lang_no_args_shows_current() {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = LangCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        match result {
            CommandResult::Message(msg) => {
                assert!(msg.contains("Current language"));
            }
            other => panic!("expected Message, got {:?}", other),
        }
    }

    #[test]
    fn test_lang_switch_valid_locale() {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = LangCommand;
        let result = cmd.execute("zh-CN", &mut ctx).unwrap();
        match result {
            CommandResult::Message(msg) => {
                assert!(msg.contains("zh-CN") || msg.contains("Switched"));
            }
            other => panic!("expected Message, got {:?}", other),
        }
    }

    #[test]
    fn test_lang_switch_invalid_locale() {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = LangCommand;
        let result = cmd.execute("invalid-locale", &mut ctx).unwrap();
        match result {
            CommandResult::Message(msg) => {
                assert!(msg.contains("Unsupported") || msg.contains("available"));
            }
            other => panic!("expected Message, got {:?}", other),
        }
    }
}

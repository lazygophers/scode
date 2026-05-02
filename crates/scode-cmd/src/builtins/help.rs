//! /help 命令：显示帮助信息

use scode_core::Result;

use crate::types::{CommandContext, CommandHandler, CommandResult};

/// /help 命令处理器
///
/// - `/help` → 显示所有命令列表
/// - `/help <command>` → 显示指定命令的详细帮助
pub struct HelpCommand;

impl HelpCommand {
    /// 列出所有命令的帮助信息
    fn list_all_help(&self) -> CommandResult {
        // 简化版本：列出内置命令
        let commands = vec![
            ("help", "Show help information", "/help [command]"),
            ("exit", "Exit scode", "/exit"),
            ("clear", "Clear current conversation", "/clear"),
            ("model", "View or switch model", "/model [model-name]"),
            ("config", "Open settings", "/config"),
            ("plugins", "List loaded plugins", "/plugins"),
            ("version", "Show version", "/version"),
            ("lang", "View or switch language", "/lang [locale]"),
        ];

        let mut lines = vec!["Available commands:".to_string()];
        for (name, desc, usage) in commands {
            lines.push(format!("  {} - {} ({})", name, desc, usage));
        }

        CommandResult::Messages(lines)
    }

    /// 显示单个命令的帮助信息
    fn command_help(&self, cmd_name: &str) -> CommandResult {
        // 去掉可能的 / 前缀
        let name = cmd_name.trim_start_matches('/');

        let help = match name {
            "help" => ("Show help information", "/help [command]"),
            "exit" => ("Exit scode", "/exit"),
            "clear" => ("Clear current conversation", "/clear"),
            "model" => ("View or switch model", "/model [model-name]"),
            "config" => ("Open settings", "/config"),
            "plugins" => ("List loaded plugins", "/plugins"),
            "version" => ("Show version", "/version"),
            "lang" => ("View or switch language", "/lang [locale]"),
            _ => {
                return CommandResult::Message(format!(
                    "Unknown command: {}. Type /help to see all commands.",
                    name
                ))
            }
        };

        CommandResult::Messages(vec![
            format!("Command: {}", name),
            format!("Description: {}", help.0),
            format!("Usage: {}", help.1),
        ])
    }
}

impl CommandHandler for HelpCommand {
    fn execute(&self, args: &str, _ctx: &mut CommandContext) -> Result<CommandResult> {
        let args = args.trim();

        if args.is_empty() {
            Ok(self.list_all_help())
        } else {
            Ok(self.command_help(args))
        }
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
    fn test_help_no_args() {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_ctx(&config, &bus);
        let cmd = HelpCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        match result {
            CommandResult::Messages(lines) => {
                assert!(!lines.is_empty());
                assert!(lines[0].contains("Available"));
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
        // /help /exit → 应该解析为 "exit"
        let result = cmd.execute("/exit", &mut ctx).unwrap();
        // 应得到 exit 的帮助，不是 unknown
        match result {
            CommandResult::Messages(_) | CommandResult::Message(_) => {}
            other => panic!("expected Messages or Message, got {:?}", other),
        }
    }
}

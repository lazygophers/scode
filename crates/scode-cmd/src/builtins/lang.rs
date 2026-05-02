//! /lang 命令：查看或切换界面语言

use scode_core::Result;
use scode_i18n::I18n;

use crate::types::{CommandContext, CommandHandler, CommandResult};

/// /lang 命令处理器
///
/// - `/lang` → 显示当前语言和可用语言列表
/// - `/lang <locale>` → 切换到指定语言
pub struct LangCommand;

impl CommandHandler for LangCommand {
    fn execute(&self, args: &str, _ctx: &mut CommandContext) -> Result<CommandResult> {
        let args = args.trim();

        if args.is_empty() {
            // 显示当前语言
            let current = I18n::current_locale();
            let available = I18n::available_locales();
            let msg = format!(
                "Current language: {} (available: {})",
                current,
                available.join(", ")
            );
            Ok(CommandResult::Message(msg))
        } else {
            // 切换语言
            let locale = args;
            match I18n::set_locale(locale) {
                Ok(()) => {
                    let msg = format!("Switched to: {}", locale);
                    Ok(CommandResult::Message(msg))
                }
                Err(_e) => {
                    let available = I18n::available_locales();
                    let msg = format!(
                        "Unsupported language: {} (available: {})",
                        locale,
                        available.join(", ")
                    );
                    Ok(CommandResult::Message(msg))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scode_config::ScodeConfig;
    use scode_core::bus::MessageBus;

    fn make_ctx<'a>(config: &'a ScodeConfig, bus: &'a MessageBus) -> CommandContext<'a> {
        // 初始化 I18n（如果还未初始化）
        let _ = scode_i18n::I18n::init("en");
        CommandContext { config, bus }
    }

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

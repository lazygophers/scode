//! /model 命令：查看或切换当前模型

use scode_core::bus::BusEvent;
use scode_core::Result;

use crate::types::{CommandContext, CommandHandler, CommandResult};

/// /model 命令处理器
///
/// - `/model` → 显示当前 provider/model
/// - `/model list` → 列出所有 provider 的所有可用模型
/// - `/model <provider/model>` → 切换到指定模型
pub struct ModelCommand;

impl CommandHandler for ModelCommand {
    fn execute(&self, args: &str, ctx: &mut CommandContext) -> Result<CommandResult> {
        let args = args.trim();

        if args.is_empty() {
            let current = &ctx.config.general.default_model;
            let msg = format!("Current model: {}", current);
            Ok(CommandResult::Message(msg))
        } else if args == "list" {
            let models = ctx.config.list_all_models();
            if models.is_empty() {
                return Ok(CommandResult::Message("No models configured.".to_string()));
            }
            let current = &ctx.config.general.default_model;
            let lines: Vec<String> = models
                .iter()
                .map(|m| {
                    if m == current {
                        format!("  * {}", m)
                    } else {
                        format!("    {}", m)
                    }
                })
                .collect();
            let msg = format!("Available models:\n{}", lines.join("\n"));
            Ok(CommandResult::Message(msg))
        } else {
            let model_ref = args.to_string();

            ctx.bus.publish(BusEvent::ModelChanged {
                model_id: model_ref.clone(),
            });

            let msg = format!("Switched to model: {}", model_ref);
            Ok(CommandResult::Message(msg))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scode_config::ScodeConfig;
    use scode_core::bus::MessageBus;

    fn make_ctx() -> (ScodeConfig, MessageBus) {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        (config, bus)
    }

    #[test]
    fn test_model_no_args_shows_current() {
        let (config, bus) = make_ctx();
        let mut ctx = CommandContext {
            config: &config,
            bus: &bus,
        };
        let cmd = ModelCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        match result {
            CommandResult::Message(msg) => {
                assert!(msg.contains("anthropic/claude-sonnet-4-6"));
            }
            other => panic!("expected Message, got {:?}", other),
        }
    }

    #[test]
    fn test_model_list() {
        let (config, bus) = make_ctx();
        let mut ctx = CommandContext {
            config: &config,
            bus: &bus,
        };
        let cmd = ModelCommand;
        let result = cmd.execute("list", &mut ctx).unwrap();
        match result {
            CommandResult::Message(msg) => {
                assert!(msg.contains("Available models:"));
                assert!(msg.contains("anthropic/claude-sonnet-4-6"));
            }
            other => panic!("expected Message, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_model_switch_publishes_event() {
        let (config, bus) = make_ctx();
        let mut ctx = CommandContext {
            config: &config,
            bus: &bus,
        };
        let mut rx = bus.subscribe();

        let cmd = ModelCommand;
        let result = cmd.execute("openai/gpt-4o", &mut ctx).unwrap();
        match result {
            CommandResult::Message(msg) => {
                assert!(msg.contains("openai/gpt-4o"));
            }
            other => panic!("expected Message, got {:?}", other),
        }

        let event = rx.recv().await.unwrap();
        match event {
            BusEvent::ModelChanged { model_id } => {
                assert_eq!(model_id, "openai/gpt-4o");
            }
            other => panic!("expected ModelChanged, got {:?}", other),
        }
    }
}

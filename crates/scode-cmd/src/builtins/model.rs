//! /model 命令：查看或切换当前模型

use scode_core::bus::BusEvent;
use scode_core::Result;

use crate::types::{CommandContext, CommandHandler, CommandResult};

/// /model 命令处理器
///
/// - `/model` → 显示当前模型名称
/// - `/model <name>` → 切换到指定模型，通过 MessageBus 发布 `BusEvent::ModelChanged`
pub struct ModelCommand;

impl CommandHandler for ModelCommand {
    fn execute(&self, args: &str, ctx: &mut CommandContext) -> Result<CommandResult> {
        let args = args.trim();

        if args.is_empty() {
            // 显示当前模型
            let current = &ctx.config.general.default_model;
            let msg = format!("Current model: {}", current);
            Ok(CommandResult::Message(msg))
        } else {
            // 切换模型
            let model_id = args.to_string();

            // 通过消息总线通知模型切换
            ctx.bus.publish(BusEvent::ModelChanged {
                model_id: model_id.clone(),
            });

            let msg = format!("Switched to model: {}", model_id);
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
                assert!(msg.contains(&config.general.default_model));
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

        // 切换模型
        let cmd = ModelCommand;
        let result = cmd.execute("claude-3-opus", &mut ctx).unwrap();
        match result {
            CommandResult::Message(msg) => {
                assert!(msg.contains("claude-3-opus"));
            }
            other => panic!("expected Message, got {:?}", other),
        }

        // 验证事件已发布
        let event = rx.recv().await.unwrap();
        match event {
            BusEvent::ModelChanged { model_id } => {
                assert_eq!(model_id, "claude-3-opus");
            }
            other => panic!("expected ModelChanged, got {:?}", other),
        }
    }
}

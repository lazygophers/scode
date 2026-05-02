// crates/scode-cmd/src/registry.rs

use crate::parser::parse_command_input;
use crate::types::{CommandContext, CommandDef, CommandResult};
use scode_core::{Result, ScodeError};
use std::collections::HashMap;
use tracing::debug;

/// 命令注册表
///
/// 管理所有已注册的 slash 命令。
/// 命令名以小写存储，查找时自动转小写（大小写不敏感）。
pub struct CommandRegistry {
    /// 以小写命令名为 key 的命令定义表
    commands: HashMap<String, CommandDef>,
}

impl CommandRegistry {
    /// 创建空的注册表
    pub fn new() -> Self {
        Self {
            commands: HashMap::new(),
        }
    }

    /// 注册一个命令
    ///
    /// 命令名自动转小写存储。
    /// 如果同名命令已注册，新注册会覆盖旧命令。
    pub fn register(&mut self, def: CommandDef) {
        let name_lower = def.name.to_lowercase();
        debug!(name = %name_lower, description = %def.description, "registering command");
        self.commands.insert(name_lower, def);
    }

    /// 解析并执行命令
    ///
    /// 从输入文本中解析命令，查找注册表，调用 handler。
    ///
    /// # Errors
    /// - 输入不是命令格式 → `ScodeError::PluginError`
    /// - 命令未注册 → `ScodeError::PluginError`（含可用命令提示）
    /// - handler 执行失败 → 透传 handler 的错误
    pub fn execute(&self, input: &str, ctx: &mut CommandContext) -> Result<CommandResult> {
        // 解析命令输入
        let parsed = parse_command_input(input).ok_or_else(|| {
            // 不是命令格式
            if input.trim().is_empty() {
                ScodeError::plugin("cmd", "empty input")
            } else {
                ScodeError::plugin("cmd", format!("not a command: {}", input))
            }
        })?;

        debug!(command = %parsed.name, args = %parsed.args, "executing command");

        // 查找命令
        let def = self.commands.get(&parsed.name).ok_or_else(|| {
            let available = self.list_available_names();
            let hint = if available.is_empty() {
                "no commands registered".to_string()
            } else {
                format!("available commands: {}", available.join(", "))
            };
            ScodeError::plugin(
                "cmd",
                format!("unknown command: '{}'. {}", parsed.name, hint),
            )
        })?;

        // 执行命令
        def.handler.execute(&parsed.args, ctx)
    }

    /// 按名称查找命令定义
    ///
    /// 名称大小写不敏感。
    pub fn get(&self, name: &str) -> Option<&CommandDef> {
        self.commands.get(&name.to_lowercase())
    }

    /// 列出所有已注册命令
    ///
    /// 返回按命令名字母序排列的引用列表。
    pub fn list(&self) -> Vec<&CommandDef> {
        let mut commands: Vec<_> = self.commands.values().collect();
        commands.sort_by(|a, b| a.name.cmp(&b.name));
        commands
    }

    /// 返回已注册命令数量
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    /// 是否为空
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    /// 列出所有可用命令名（用于错误提示）
    fn list_available_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.commands.keys().cloned().collect();
        names.sort();
        names
    }
}

impl Default for CommandRegistry {
    fn default() -> Self {
        Self::new()
    }
}

// 为 CommandDef 实现 Debug
impl std::fmt::Debug for CommandRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommandRegistry")
            .field("count", &self.commands.len())
            .field("commands", &self.commands)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::CommandHandler;
    use scode_config::ScodeConfig;
    use scode_core::bus::MessageBus;

    // ── 测试辅助函数 ──

    struct EchoHandler;
    impl CommandHandler for EchoHandler {
        fn execute(&self, args: &str, _ctx: &mut CommandContext) -> Result<CommandResult> {
            Ok(CommandResult::Message(format!("echo: {}", args)))
        }
    }

    struct ExitHandler;
    impl CommandHandler for ExitHandler {
        fn execute(&self, _args: &str, _ctx: &mut CommandContext) -> Result<CommandResult> {
            Ok(CommandResult::Exit)
        }
    }

    struct FailHandler;
    impl CommandHandler for FailHandler {
        fn execute(&self, _args: &str, _ctx: &mut CommandContext) -> Result<CommandResult> {
            Err(ScodeError::plugin("test", "handler failed"))
        }
    }

    fn make_command(name: &str, handler: Box<dyn CommandHandler>) -> CommandDef {
        CommandDef {
            name: name.to_string(),
            description: format!("{} command", name),
            usage: format!("/{}", name),
            handler,
        }
    }

    fn make_context<'a>(config: &'a ScodeConfig, bus: &'a MessageBus) -> CommandContext<'a> {
        CommandContext { config, bus }
    }

    // ── 测试用例 ──

    #[test]
    fn test_new_registry_is_empty() {
        let registry = CommandRegistry::new();
        assert!(registry.is_empty());
        assert_eq!(registry.len(), 0);
    }

    #[test]
    fn test_register_command() {
        let mut registry = CommandRegistry::new();
        let cmd = make_command("test", Box::new(EchoHandler));
        registry.register(cmd);

        assert_eq!(registry.len(), 1);
        assert!(!registry.is_empty());
    }

    #[test]
    fn test_register_multiple_commands() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("help", Box::new(EchoHandler)));
        registry.register(make_command("exit", Box::new(ExitHandler)));

        assert_eq!(registry.len(), 2);
    }

    #[test]
    fn test_register_overwrites_existing() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("test", Box::new(EchoHandler)));
        assert_eq!(registry.len(), 1);

        // 注册同名命令应覆盖
        registry.register(make_command("test", Box::new(ExitHandler)));
        assert_eq!(registry.len(), 1);
    }

    #[test]
    fn test_register_name_lowercased() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("TEST", Box::new(EchoHandler)));
        registry.register(make_command("TeSt", Box::new(ExitHandler)));

        // 应自动转小写，后者覆盖前者
        assert_eq!(registry.len(), 1);
    }

    #[test]
    fn test_get_existing_command() {
        let mut registry = CommandRegistry::new();
        let cmd = make_command("help", Box::new(EchoHandler));
        registry.register(cmd);

        let found = registry.get("help");
        assert!(found.is_some());
        assert_eq!(found.unwrap().name, "help");
    }

    #[test]
    fn test_get_case_insensitive() {
        let mut registry = CommandRegistry::new();
        let cmd = make_command("help", Box::new(EchoHandler));
        registry.register(cmd);

        assert!(registry.get("help").is_some());
        assert!(registry.get("HELP").is_some());
        assert!(registry.get("HeLp").is_some());
    }

    #[test]
    fn test_get_nonexistent() {
        let registry = CommandRegistry::new();
        assert!(registry.get("nonexistent").is_none());
    }

    #[test]
    fn test_list_empty() {
        let registry = CommandRegistry::new();
        assert!(registry.list().is_empty());
    }

    #[test]
    fn test_list_sorted() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("zebra", Box::new(EchoHandler)));
        registry.register(make_command("apple", Box::new(EchoHandler)));
        registry.register(make_command("banana", Box::new(EchoHandler)));

        let list = registry.list();
        let names: Vec<_> = list.iter().map(|c| &c.name).collect();
        assert_eq!(names, vec!["apple", "banana", "zebra"]);
    }

    #[test]
    fn test_execute_simple_command() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("echo", Box::new(EchoHandler)));

        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_context(&config, &bus);

        let result = registry.execute("/echo hello world", &mut ctx);
        assert!(result.is_ok());
        assert_eq!(
            result.unwrap(),
            CommandResult::Message("echo: hello world".to_string())
        );
    }

    #[test]
    fn test_execute_no_args() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("exit", Box::new(ExitHandler)));

        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_context(&config, &bus);

        let result = registry.execute("/exit", &mut ctx);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), CommandResult::Exit);
    }

    #[test]
    fn test_execute_case_insensitive() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("echo", Box::new(EchoHandler)));

        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_context(&config, &bus);

        // /ECHO 应该与 /echo 等价
        let result = registry.execute("/ECHO test", &mut ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_execute_exit_command() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("exit", Box::new(ExitHandler)));

        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_context(&config, &bus);

        let result = registry.execute("/exit", &mut ctx);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), CommandResult::Exit);
    }

    #[test]
    fn test_execute_unknown_command() {
        let registry = CommandRegistry::new();

        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_context(&config, &bus);

        let result = registry.execute("/unknown", &mut ctx);
        assert!(result.is_err());
    }

    #[test]
    fn test_execute_invalid_input() {
        let registry = CommandRegistry::new();

        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_context(&config, &bus);

        // 不是命令格式
        let result = registry.execute("not a command", &mut ctx);
        assert!(result.is_err());
    }

    #[test]
    fn test_execute_slash_only() {
        let registry = CommandRegistry::new();

        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_context(&config, &bus);

        let result = registry.execute("/", &mut ctx);
        assert!(result.is_err());
    }

    #[test]
    fn test_execute_handler_error() {
        let mut registry = CommandRegistry::new();
        registry.register(make_command("fail", Box::new(FailHandler)));

        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        let mut ctx = make_context(&config, &bus);

        let result = registry.execute("/fail", &mut ctx);
        assert!(result.is_err());
    }
}

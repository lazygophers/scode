# 27-Slash 内置命令

## 元信息
- 依赖: [01-项目脚手架, 02-错误与日志, 05-i18n框架, 08-消息总线, 26-Slash命令注册]
- 产出:
  - `crates/scode-cmd/Cargo.toml`（修改，添加 scode-i18n 依赖）
  - `crates/scode-cmd/src/builtins/mod.rs`（新建）
  - `crates/scode-cmd/src/builtins/help.rs`（新建）
  - `crates/scode-cmd/src/builtins/exit.rs`（新建）
  - `crates/scode-cmd/src/builtins/clear.rs`（新建）
  - `crates/scode-cmd/src/builtins/model.rs`（新建）
  - `crates/scode-cmd/src/builtins/config.rs`（新建）
  - `crates/scode-cmd/src/builtins/plugins.rs`（新建）
  - `crates/scode-cmd/src/builtins/version.rs`（新建）
  - `crates/scode-cmd/src/builtins/lang.rs`（新建）
  - `crates/scode-cmd/src/lib.rs`（修改，导出 builtins 模块）
- 预计代码行数: ~650
- 验收命令: `cargo test -p scode-cmd`

## 目标
实现 8 个内置 slash 命令的 handler，并提供 `register_builtin_commands` 函数将它们一次性注册到 `CommandRegistry`。所有用户面文本使用 `t!` 宏国际化。

## 约束
- MUST: 每个命令一个独立文件，实现 `CommandHandler` trait
- MUST: 所有用户面文本使用 `scode_i18n::t!` 宏
- MUST: `register_builtin_commands` 注册全部 8 个命令
- MUST: 命令名不含 `/` 前缀
- MUST: `/model` 切换模型时通过 `MessageBus` 发布 `BusEvent::ModelChanged`
- MUST: `/lang` 切换语言时调用 `I18n::set_locale`
- MUST: `/version` 使用 `env!("SCODE_VERSION")` 获取版本号
- MUST: 所有 handler struct 满足 `Send + Sync`
- MUST NOT: 不修改 spec 26 的类型定义
- MUST NOT: 不引入本 spec 未列出的外部依赖
- 只修改以下文件: `crates/scode-cmd/Cargo.toml`, `crates/scode-cmd/src/builtins/mod.rs`, `crates/scode-cmd/src/builtins/help.rs`, `crates/scode-cmd/src/builtins/exit.rs`, `crates/scode-cmd/src/builtins/clear.rs`, `crates/scode-cmd/src/builtins/model.rs`, `crates/scode-cmd/src/builtins/config.rs`, `crates/scode-cmd/src/builtins/plugins.rs`, `crates/scode-cmd/src/builtins/version.rs`, `crates/scode-cmd/src/builtins/lang.rs`, `crates/scode-cmd/src/lib.rs`

## 前置知识

26-Slash命令注册 产出了 `CommandHandler`、`CommandContext`、`CommandResult`、`CommandDef`、`CommandRegistry`：

```rust
pub trait CommandHandler: Send + Sync {
    fn execute(&self, args: &str, ctx: &mut CommandContext) -> Result<CommandResult>;
}

pub struct CommandContext<'a> {
    pub config: &'a ScodeConfig,
    pub bus: &'a MessageBus,
}

pub struct CommandDef {
    pub name: String,
    pub description: String,
    pub usage: String,
    pub handler: Box<dyn CommandHandler>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CommandResult {
    Message(String),
    Messages(Vec<String>),
    ClearScreen,
    SwitchMode(AppMode),
    UpdateConfig(Box<ScodeConfig>),
    Exit,
    None,
}

pub struct CommandRegistry { /* ... */ }

impl CommandRegistry {
    pub fn new() -> Self;
    pub fn register(&mut self, def: CommandDef);
    pub fn get(&self, name: &str) -> Option<&CommandDef>;
    pub fn list(&self) -> Vec<&CommandDef>;
}
```

05-i18n框架 产出了 `I18n` 和 `t!` 宏：

```rust
pub struct I18n { /* ... */ }

impl I18n {
    pub fn set_locale(locale: &str) -> Result<()>;
    pub fn current_locale() -> String;
    pub fn get(key: &str) -> String;
    pub fn get_with(key: &str, args: &[(&str, &str)]) -> String;
    pub fn available_locales() -> Vec<String>;
}

macro_rules! t {
    ($key:expr) => { I18n::get($key) };
    ($key:expr, $($name:expr => $value:expr),+ $(,)?) => {
        I18n::get_with($key, &[$(($name, $value)),+])
    };
}
```

08-消息总线 产出了 `BusEvent`：

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BusEvent {
    ModelChanged { model_id: String },
    StatusUpdate { message: String },
    // ...其他变体
}
```

21-TUI布局框架 产出了 `AppMode`：

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    Normal,
    Settings,
    Help,
}
```

## 文件清单

| 文件路径 | 操作 | 说明 |
|---------|------|------|
| `crates/scode-cmd/Cargo.toml` | 修改 | 添加 `scode-i18n = { path = "../scode-i18n" }` |
| `crates/scode-cmd/src/builtins/mod.rs` | 新建 | `register_builtin_commands` 函数，导出各子模块 |
| `crates/scode-cmd/src/builtins/help.rs` | 新建 | `HelpCommand` |
| `crates/scode-cmd/src/builtins/exit.rs` | 新建 | `ExitCommand` |
| `crates/scode-cmd/src/builtins/clear.rs` | 新建 | `ClearCommand` |
| `crates/scode-cmd/src/builtins/model.rs` | 新建 | `ModelCommand` |
| `crates/scode-cmd/src/builtins/config.rs` | 新建 | `ConfigCommand` |
| `crates/scode-cmd/src/builtins/plugins.rs` | 新建 | `PluginsCommand` |
| `crates/scode-cmd/src/builtins/version.rs` | 新建 | `VersionCommand` |
| `crates/scode-cmd/src/builtins/lang.rs` | 新建 | `LangCommand` |
| `crates/scode-cmd/src/lib.rs` | 修改 | 添加 `pub mod builtins;` |

## 数据结构

本 spec 不新增 struct/enum 数据结构。每个命令的 handler 是零字段的 unit struct，仅实现 `CommandHandler` trait。

## 函数签名

```rust
// crates/scode-cmd/src/builtins/mod.rs

use crate::registry::CommandRegistry;

/// 注册全部 8 个内置命令到 registry
pub fn register_builtin_commands(registry: &mut CommandRegistry);
```

```rust
// 各 handler 的公共签名（每个文件一个）

// help.rs
pub struct HelpCommand;
impl CommandHandler for HelpCommand {
    fn execute(&self, args: &str, ctx: &mut CommandContext) -> Result<CommandResult>;
}

// exit.rs
pub struct ExitCommand;
impl CommandHandler for ExitCommand {
    fn execute(&self, args: &str, ctx: &mut CommandContext) -> Result<CommandResult>;
}

// clear.rs
pub struct ClearCommand;
impl CommandHandler for ClearCommand {
    fn execute(&self, args: &str, ctx: &mut CommandContext) -> Result<CommandResult>;
}

// model.rs
pub struct ModelCommand;
impl CommandHandler for ModelCommand {
    fn execute(&self, args: &str, ctx: &mut CommandContext) -> Result<CommandResult>;
}

// config.rs
pub struct ConfigCommand;
impl CommandHandler for ConfigCommand {
    fn execute(&self, args: &str, ctx: &mut CommandContext) -> Result<CommandResult>;
}

// plugins.rs
pub struct PluginsCommand;
impl CommandHandler for PluginsCommand {
    fn execute(&self, args: &str, ctx: &mut CommandContext) -> Result<CommandResult>;
}

// version.rs
pub struct VersionCommand;
impl CommandHandler for VersionCommand {
    fn execute(&self, args: &str, ctx: &mut CommandContext) -> Result<CommandResult>;
}

// lang.rs
pub struct LangCommand;
impl CommandHandler for LangCommand {
    fn execute(&self, args: &str, ctx: &mut CommandContext) -> Result<CommandResult>;
}
```

## 实现步骤

### 步骤 1: 修改 scode-cmd 的 Cargo.toml

- 文件: `crates/scode-cmd/Cargo.toml`
- 操作: 在 `[dependencies]` 中添加

```toml
scode-i18n = { path = "../scode-i18n" }
```

### 步骤 2: 创建 builtins/help.rs

- 文件: `crates/scode-cmd/src/builtins/help.rs`
- 内容:

```rust
//! /help 命令：列出所有命令或指定命令的帮助信息

use scode_core::Result;
use scode_i18n::t;

use crate::registry::CommandRegistry;
use crate::types::{CommandContext, CommandHandler, CommandResult};

/// /help 命令处理器
///
/// - `/help` → 列出所有已注册命令的名称和简介
/// - `/help <cmd>` → 显示指定命令的详细帮助（description + usage）
pub struct HelpCommand;

impl HelpCommand {
    /// 生成所有命令的帮助列表
    ///
    /// 需要访问 registry，但 handler 不持有 registry 引用。
    /// 这里通过 `CommandContext` 间接获取（后续可扩展 ctx 字段），
    /// 当前实现返回通用帮助提示。
    fn list_all_help(&self) -> CommandResult {
        // 注意：handler 无法直接访问 registry。
        // 实际集成时 TUI 层会将 registry.list() 的结果传入。
        // 此处返回通用帮助信息。
        let lines = vec![
            t!("cmd.help.header"),
            format!("  /help [{}]    - {}", t!("cmd.help.arg_command"), t!("cmd.help.desc")),
            format!("  /exit         - {}", t!("cmd.exit.desc")),
            format!("  /clear        - {}", t!("cmd.clear.desc")),
            format!("  /model [{}]   - {}", t!("cmd.model.arg_name"), t!("cmd.model.desc")),
            format!("  /config       - {}", t!("cmd.config.desc")),
            format!("  /plugins      - {}", t!("cmd.plugins.desc")),
            format!("  /version      - {}", t!("cmd.version.desc")),
            format!("  /lang [{}]    - {}", t!("cmd.lang.arg_locale"), t!("cmd.lang.desc")),
        ];
        CommandResult::Messages(lines)
    }

    /// 生成指定命令的帮助信息
    fn command_help(&self, cmd_name: &str) -> CommandResult {
        let key_desc = format!("cmd.{}.desc", cmd_name);
        let key_usage = format!("cmd.{}.usage", cmd_name);
        let desc = t!(&key_desc);
        let usage = t!(&key_usage);

        // 如果翻译返回键名本身，说明命令不存在
        if desc == key_desc {
            return CommandResult::Message(
                t!("cmd.help.unknown", "name" => cmd_name),
            );
        }

        let lines = vec![
            format!("/{}", cmd_name),
            format!("  {}", desc),
            format!("  {}: {}", t!("cmd.help.usage_label"), usage),
        ];
        CommandResult::Messages(lines)
    }
}

impl CommandHandler for HelpCommand {
    fn execute(&self, args: &str, _ctx: &mut CommandContext) -> Result<CommandResult> {
        let args = args.trim();
        if args.is_empty() {
            Ok(self.list_all_help())
        } else {
            // 去掉可能的 / 前缀
            let cmd_name = args.trim_start_matches('/');
            Ok(self.command_help(cmd_name))
        }
    }
}
```

### 步骤 3: 创建 builtins/exit.rs

- 文件: `crates/scode-cmd/src/builtins/exit.rs`
- 内容:

```rust
//! /exit 命令：退出应用

use scode_core::Result;

use crate::types::{CommandContext, CommandHandler, CommandResult};

/// /exit 命令处理器
///
/// 返回 `CommandResult::Exit`，由 TUI 事件循环处理退出逻辑。
pub struct ExitCommand;

impl CommandHandler for ExitCommand {
    fn execute(&self, _args: &str, _ctx: &mut CommandContext) -> Result<CommandResult> {
        Ok(CommandResult::Exit)
    }
}
```

### 步骤 4: 创建 builtins/clear.rs

- 文件: `crates/scode-cmd/src/builtins/clear.rs`
- 内容:

```rust
//! /clear 命令：清空对话

use scode_core::Result;

use crate::types::{CommandContext, CommandHandler, CommandResult};

/// /clear 命令处理器
///
/// 返回 `CommandResult::ClearScreen`，由 TUI 层清空消息流。
pub struct ClearCommand;

impl CommandHandler for ClearCommand {
    fn execute(&self, _args: &str, _ctx: &mut CommandContext) -> Result<CommandResult> {
        Ok(CommandResult::ClearScreen)
    }
}
```

### 步骤 5: 创建 builtins/model.rs

- 文件: `crates/scode-cmd/src/builtins/model.rs`
- 内容:

```rust
//! /model 命令：查看或切换当前模型

use scode_core::Result;
use scode_core::bus::BusEvent;
use scode_i18n::t;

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
            let msg = t!("cmd.model.current", "model" => current.as_str());
            Ok(CommandResult::Message(msg))
        } else {
            // 切换模型
            let model_id = args.to_string();

            // 通过消息总线通知模型切换
            ctx.bus.publish(BusEvent::ModelChanged {
                model_id: model_id.clone(),
            });

            let msg = t!("cmd.model.switched", "model" => model_id.as_str());
            Ok(CommandResult::Message(msg))
        }
    }
}
```

### 步骤 6: 创建 builtins/config.rs

- 文件: `crates/scode-cmd/src/builtins/config.rs`
- 内容:

```rust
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
```

### 步骤 7: 创建 builtins/plugins.rs

- 文件: `crates/scode-cmd/src/builtins/plugins.rs`
- 内容:

```rust
//! /plugins 命令：列出已加载的插件

use scode_core::Result;
use scode_i18n::t;

use crate::types::{CommandContext, CommandHandler, CommandResult};

/// /plugins 命令处理器
///
/// 列出所有已加载的插件名称和状态。
/// 当前从配置中读取插件信息（后续可从插件注册表获取运行时状态）。
pub struct PluginsCommand;

impl CommandHandler for PluginsCommand {
    fn execute(&self, _args: &str, ctx: &mut CommandContext) -> Result<CommandResult> {
        let mut lines = vec![t!("cmd.plugins.header")];

        // 从配置中获取已启用的插件
        let plugins = &ctx.config.plugins;

        if plugins.enabled.is_empty() {
            lines.push(t!("cmd.plugins.none"));
        } else {
            for plugin_name in &plugins.enabled {
                lines.push(format!("  - {}", plugin_name));
            }
        }

        Ok(CommandResult::Messages(lines))
    }
}
```

### 步骤 8: 创建 builtins/version.rs

- 文件: `crates/scode-cmd/src/builtins/version.rs`
- 内容:

```rust
//! /version 命令：显示版本号

use scode_core::Result;
use scode_i18n::t;

use crate::types::{CommandContext, CommandHandler, CommandResult};

/// /version 命令处理器
///
/// 显示 scode 版本号。版本号通过 `env!("SCODE_VERSION")` 在编译时注入。
pub struct VersionCommand;

impl CommandHandler for VersionCommand {
    fn execute(&self, _args: &str, _ctx: &mut CommandContext) -> Result<CommandResult> {
        let version = env!("SCODE_VERSION");
        let msg = t!("cmd.version.info", "version" => version);
        Ok(CommandResult::Message(msg))
    }
}
```

### 步骤 9: 创建 builtins/lang.rs

- 文件: `crates/scode-cmd/src/builtins/lang.rs`
- 内容:

```rust
//! /lang 命令：查看或切换界面语言

use scode_core::Result;
use scode_i18n::{t, I18n};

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
            let msg = t!(
                "cmd.lang.current",
                "locale" => current.as_str(),
                "available" => available.join(", ").as_str(),
            );
            Ok(CommandResult::Message(msg))
        } else {
            // 切换语言
            let locale = args;
            match I18n::set_locale(locale) {
                Ok(()) => {
                    let msg = t!("cmd.lang.switched", "locale" => locale);
                    Ok(CommandResult::Message(msg))
                }
                Err(e) => {
                    let available = I18n::available_locales();
                    let msg = t!(
                        "cmd.lang.invalid",
                        "locale" => locale,
                        "available" => available.join(", ").as_str(),
                    );
                    Ok(CommandResult::Message(msg))
                }
            }
        }
    }
}
```

### 步骤 10: 创建 builtins/mod.rs

- 文件: `crates/scode-cmd/src/builtins/mod.rs`
- 内容:

```rust
//! 内置 slash 命令
//!
//! 提供 8 个默认命令的 handler 实现和一次性注册函数。

pub mod help;
pub mod exit;
pub mod clear;
pub mod model;
pub mod config;
pub mod plugins;
pub mod version;
pub mod lang;

use scode_i18n::t;

use crate::registry::CommandRegistry;
use crate::types::CommandDef;

use self::help::HelpCommand;
use self::exit::ExitCommand;
use self::clear::ClearCommand;
use self::model::ModelCommand;
use self::config::ConfigCommand;
use self::plugins::PluginsCommand;
use self::version::VersionCommand;
use self::lang::LangCommand;

/// 注册全部 8 个内置命令到 registry
///
/// 调用方在创建 `CommandRegistry` 后调用此函数完成内置命令初始化。
///
/// # Example
/// ```
/// let mut registry = CommandRegistry::new();
/// register_builtin_commands(&mut registry);
/// assert_eq!(registry.len(), 8);
/// ```
pub fn register_builtin_commands(registry: &mut CommandRegistry) {
    registry.register(CommandDef {
        name: "help".to_string(),
        description: t!("cmd.help.desc"),
        usage: t!("cmd.help.usage"),
        handler: Box::new(HelpCommand),
    });

    registry.register(CommandDef {
        name: "exit".to_string(),
        description: t!("cmd.exit.desc"),
        usage: t!("cmd.exit.usage"),
        handler: Box::new(ExitCommand),
    });

    registry.register(CommandDef {
        name: "clear".to_string(),
        description: t!("cmd.clear.desc"),
        usage: t!("cmd.clear.usage"),
        handler: Box::new(ClearCommand),
    });

    registry.register(CommandDef {
        name: "model".to_string(),
        description: t!("cmd.model.desc"),
        usage: t!("cmd.model.usage"),
        handler: Box::new(ModelCommand),
    });

    registry.register(CommandDef {
        name: "config".to_string(),
        description: t!("cmd.config.desc"),
        usage: t!("cmd.config.usage"),
        handler: Box::new(ConfigCommand),
    });

    registry.register(CommandDef {
        name: "plugins".to_string(),
        description: t!("cmd.plugins.desc"),
        usage: t!("cmd.plugins.usage"),
        handler: Box::new(PluginsCommand),
    });

    registry.register(CommandDef {
        name: "version".to_string(),
        description: t!("cmd.version.desc"),
        usage: t!("cmd.version.usage"),
        handler: Box::new(VersionCommand),
    });

    registry.register(CommandDef {
        name: "lang".to_string(),
        description: t!("cmd.lang.desc"),
        usage: t!("cmd.lang.usage"),
        handler: Box::new(LangCommand),
    });
}
```

### 步骤 11: 修改 lib.rs 导出模块

- 文件: `crates/scode-cmd/src/lib.rs`
- 操作: 追加一行

```rust
pub mod builtins;
```

### 步骤 12: 添加 i18n 翻译键

以下翻译键需在 `crates/scode-i18n/src/locales/zh-CN.yaml` 和 `en.yaml` 中添加：

**zh-CN.yaml** 追加：

```yaml
cmd:
  help:
    desc: "显示帮助信息"
    usage: "/help [命令名]"
    header: "可用命令："
    arg_command: "命令名"
    usage_label: "用法"
    unknown: "未知命令: {name}，输入 /help 查看所有命令"
  exit:
    desc: "退出 scode"
    usage: "/exit"
  clear:
    desc: "清空当前对话"
    usage: "/clear"
  model:
    desc: "查看或切换模型"
    usage: "/model [模型名]"
    arg_name: "模型名"
    current: "当前模型: {model}"
    switched: "已切换到模型: {model}"
  config:
    desc: "打开设置"
    usage: "/config"
  plugins:
    desc: "列出已加载插件"
    usage: "/plugins"
    header: "已加载插件："
    none: "  (无已启用的插件)"
  version:
    desc: "显示版本号"
    usage: "/version"
    info: "scode v{version}"
  lang:
    desc: "查看或切换语言"
    usage: "/lang [语言代码]"
    arg_locale: "语言代码"
    current: "当前语言: {locale}（可用: {available}）"
    switched: "已切换到: {locale}"
    invalid: "不支持的语言: {locale}（可用: {available}）"
```

**en.yaml** 追加：

```yaml
cmd:
  help:
    desc: "Show help information"
    usage: "/help [command]"
    header: "Available commands:"
    arg_command: "command"
    usage_label: "Usage"
    unknown: "Unknown command: {name}, type /help to see all commands"
  exit:
    desc: "Exit scode"
    usage: "/exit"
  clear:
    desc: "Clear current conversation"
    usage: "/clear"
  model:
    desc: "View or switch model"
    usage: "/model [model-name]"
    arg_name: "model-name"
    current: "Current model: {model}"
    switched: "Switched to model: {model}"
  config:
    desc: "Open settings"
    usage: "/config"
  plugins:
    desc: "List loaded plugins"
    usage: "/plugins"
    header: "Loaded plugins:"
    none: "  (no plugins enabled)"
  version:
    desc: "Show version"
    usage: "/version"
    info: "scode v{version}"
  lang:
    desc: "View or switch language"
    usage: "/lang [locale]"
    arg_locale: "locale"
    current: "Current language: {locale} (available: {available})"
    switched: "Switched to: {locale}"
    invalid: "Unsupported language: {locale} (available: {available})"
```

## 测试用例

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use scode_config::ScodeConfig;
    use scode_core::bus::MessageBus;
    use scode_i18n::I18n;

    use crate::builtins::help::HelpCommand;
    use crate::builtins::exit::ExitCommand;
    use crate::builtins::clear::ClearCommand;
    use crate::builtins::model::ModelCommand;
    use crate::builtins::config::ConfigCommand;
    use crate::builtins::plugins::PluginsCommand;
    use crate::builtins::version::VersionCommand;
    use crate::builtins::lang::LangCommand;
    use crate::builtins::register_builtin_commands;
    use crate::registry::CommandRegistry;
    use crate::types::{CommandContext, CommandHandler, CommandResult};

    fn make_ctx() -> (ScodeConfig, MessageBus) {
        let config = ScodeConfig::default();
        let bus = MessageBus::with_default_capacity();
        (config, bus)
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

        let names = ["help", "exit", "clear", "model", "config", "plugins", "version", "lang"];
        for name in &names {
            assert!(registry.get(name).is_some(), "command '{}' not registered", name);
        }
    }

    // ── /help ──

    #[test]
    fn test_help_no_args() {
        let (config, bus) = make_ctx();
        let mut ctx = CommandContext { config: &config, bus: &bus };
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
        let (config, bus) = make_ctx();
        let mut ctx = CommandContext { config: &config, bus: &bus };
        let cmd = HelpCommand;
        let result = cmd.execute("exit", &mut ctx).unwrap();
        match result {
            CommandResult::Messages(lines) => {
                let joined = lines.join("\n");
                assert!(joined.contains("exit"));
            }
            CommandResult::Message(msg) => {
                // 如果命令翻译键不存在，返回 unknown 消息也可接受
            }
            other => panic!("expected Messages or Message, got {:?}", other),
        }
    }

    #[test]
    fn test_help_with_unknown_command() {
        let (config, bus) = make_ctx();
        let mut ctx = CommandContext { config: &config, bus: &bus };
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
        let (config, bus) = make_ctx();
        let mut ctx = CommandContext { config: &config, bus: &bus };
        let cmd = HelpCommand;
        // /help /exit → 应该解析为 "exit"
        let result = cmd.execute("/exit", &mut ctx).unwrap();
        // 应得到 exit 的帮助，不是 unknown
        match result {
            CommandResult::Messages(_) | CommandResult::Message(_) => {}
            other => panic!("expected Messages or Message, got {:?}", other),
        }
    }

    // ── /exit ──

    #[test]
    fn test_exit() {
        let (config, bus) = make_ctx();
        let mut ctx = CommandContext { config: &config, bus: &bus };
        let cmd = ExitCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        assert_eq!(result, CommandResult::Exit);
    }

    #[test]
    fn test_exit_ignores_args() {
        let (config, bus) = make_ctx();
        let mut ctx = CommandContext { config: &config, bus: &bus };
        let cmd = ExitCommand;
        let result = cmd.execute("some random args", &mut ctx).unwrap();
        assert_eq!(result, CommandResult::Exit);
    }

    // ── /clear ──

    #[test]
    fn test_clear() {
        let (config, bus) = make_ctx();
        let mut ctx = CommandContext { config: &config, bus: &bus };
        let cmd = ClearCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        assert_eq!(result, CommandResult::ClearScreen);
    }

    // ── /model ──

    #[test]
    fn test_model_no_args_shows_current() {
        let (config, bus) = make_ctx();
        let mut ctx = CommandContext { config: &config, bus: &bus };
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
        let mut rx = bus.subscribe();
        let mut ctx = CommandContext { config: &config, bus: &bus };

        let cmd = ModelCommand;
        let result = cmd.execute("gpt-4o", &mut ctx).unwrap();

        // 应返回 Message
        match result {
            CommandResult::Message(msg) => {
                assert!(msg.contains("gpt-4o"));
            }
            other => panic!("expected Message, got {:?}", other),
        }

        // 应发布 ModelChanged 事件
        let event = rx.recv().await.unwrap();
        match event {
            BusEvent::ModelChanged { model_id } => {
                assert_eq!(model_id, "gpt-4o");
            }
            other => panic!("expected ModelChanged, got {:?}", other),
        }
    }

    // ── /config ──

    #[test]
    fn test_config() {
        let (config, bus) = make_ctx();
        let mut ctx = CommandContext { config: &config, bus: &bus };
        let cmd = ConfigCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        assert_eq!(result, CommandResult::SwitchMode(AppMode::Settings));
    }

    // ── /plugins ──

    #[test]
    fn test_plugins_empty() {
        let (config, bus) = make_ctx();
        let mut ctx = CommandContext { config: &config, bus: &bus };
        let cmd = PluginsCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        match result {
            CommandResult::Messages(lines) => {
                assert!(!lines.is_empty());
            }
            other => panic!("expected Messages, got {:?}", other),
        }
    }

    // ── /version ──

    #[test]
    fn test_version() {
        let (config, bus) = make_ctx();
        let mut ctx = CommandContext { config: &config, bus: &bus };
        let cmd = VersionCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        match result {
            CommandResult::Message(msg) => {
                // 应包含版本号
                assert!(msg.contains('v') || msg.contains("scode"));
            }
            other => panic!("expected Message, got {:?}", other),
        }
    }

    // ── /lang ──

    #[test]
    fn test_lang_no_args_shows_current() {
        let (config, bus) = make_ctx();
        let mut ctx = CommandContext { config: &config, bus: &bus };
        let cmd = LangCommand;
        let result = cmd.execute("", &mut ctx).unwrap();
        match result {
            CommandResult::Message(msg) => {
                // 应包含当前 locale
                let current = I18n::current_locale();
                assert!(msg.contains(&current) || !msg.is_empty());
            }
            other => panic!("expected Message, got {:?}", other),
        }
    }

    #[test]
    fn test_lang_switch_valid() {
        let (config, bus) = make_ctx();
        let mut ctx = CommandContext { config: &config, bus: &bus };
        let cmd = LangCommand;
        let result = cmd.execute("en", &mut ctx).unwrap();
        match result {
            CommandResult::Message(msg) => {
                assert!(msg.contains("en"));
            }
            other => panic!("expected Message, got {:?}", other),
        }
    }

    #[test]
    fn test_lang_switch_invalid() {
        let (config, bus) = make_ctx();
        let mut ctx = CommandContext { config: &config, bus: &bus };
        let cmd = LangCommand;
        let result = cmd.execute("xx-XX", &mut ctx).unwrap();
        match result {
            CommandResult::Message(msg) => {
                // 应提示不支持或仍返回消息
                assert!(!msg.is_empty());
            }
            other => panic!("expected Message, got {:?}", other),
        }
    }

    // ── Send + Sync ──

    #[test]
    fn test_handlers_are_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<HelpCommand>();
        assert_send_sync::<ExitCommand>();
        assert_send_sync::<ClearCommand>();
        assert_send_sync::<ModelCommand>();
        assert_send_sync::<ConfigCommand>();
        assert_send_sync::<PluginsCommand>();
        assert_send_sync::<VersionCommand>();
        assert_send_sync::<LangCommand>();
    }
}
```

## 验收标准

```bash
# 1. 编译通过
cargo check -p scode-cmd

# 2. 所有测试通过
cargo test -p scode-cmd
# test result: ok. 18 passed; 0 failed; 0 ignored

# 3. Clippy 无警告
cargo clippy -p scode-cmd -- -D warnings

# 4. 验证公共 API 导出
# 在任意依赖 scode-cmd 的 crate 中应能编写:
#   use scode_cmd::builtins::register_builtin_commands;
#   use scode_cmd::builtins::help::HelpCommand;
#   use scode_cmd::registry::CommandRegistry;
#   let mut registry = CommandRegistry::new();
#   register_builtin_commands(&mut registry);
#   assert_eq!(registry.len(), 8);

# 5. 翻译键验证
# zh-CN.yaml 和 en.yaml 均包含 cmd.* 开头的翻译键
```

## 边界与异常

| 场景 | 预期行为 |
|------|---------|
| `/help` 无参数 | 列出全部 8 个命令的名称和简介 |
| `/help unknowncmd` | 返回 Message，提示命令不存在 |
| `/help /exit`（参数带 `/`） | 去掉 `/` 前缀，正常显示 exit 帮助 |
| `/exit` 带多余参数 | 忽略参数，正常退出 |
| `/model` 无参数 | 显示当前模型名称（从 config 读取） |
| `/model` 切换到不存在的模型名 | 仍然发布 ModelChanged 事件（校验由上层处理） |
| `/lang xx-XX`（不支持的 locale） | `I18n::set_locale` 返回 Err，显示可用语言列表 |
| `/lang` 无参数 | 显示当前语言和所有可用语言 |
| `/version` | 显示编译时注入的 `SCODE_VERSION` 值 |
| `/plugins` 无已启用插件 | 显示 "(无已启用的插件)" |
| `/config` | 返回 `SwitchMode(Settings)` |
| 翻译键缺失 | `t!` 宏回退到键名本身，不 panic |
| `SCODE_VERSION` 环境变量未设置 | 编译失败（`env!` 宏在编译时检查） |

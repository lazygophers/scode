// crates/scode/src/startup.rs

use std::sync::Arc;
use tracing::warn;

use scode_agent_md::AgentMdLoader;
use scode_cmd::register_builtin_commands;
use scode_cmd::CommandRegistry;
use scode_config::{ConfigLoader, ConfigOverrides, ScodeConfig};
use scode_core::bus::MessageBus;
use scode_core::logging::init_logging;
use scode_i18n::I18n;
use scode_llm::context::SlidingWindowStrategy;
use scode_plugin::context::ContextAssembler;
use scode_plugin::registry::PluginRegistry;
use scode_plugin::types::Conversation;
use scode_provider_anthropic::register_anthropic;
use scode_tui::app::App;
use scode_tui::message_flow::MessageFlowState;
use tokio_util::sync::CancellationToken;

use crate::cli::Cli;

/// 启动序列产出的所有运行时状态
#[allow(dead_code)]
pub struct RuntimeState {
    pub config: ScodeConfig,
    pub bus: Arc<MessageBus>,
    pub registry: PluginRegistry,
    pub command_registry: CommandRegistry,
    pub context_assembler: ContextAssembler,
    pub sliding_window: SlidingWindowStrategy,
    pub conversation: Conversation,
    pub app: App,
    pub message_flow: MessageFlowState,
    pub cancel_token: CancellationToken,
}

/// 执行完整启动序列（步骤 1-13），返回运行时状态。
///
/// 配置加载失败时提示用户选择继续（默认配置）或中止。
/// 非致命错误（插件初始化失败）→ warn 日志后继续。
pub fn bootstrap(cli: &Cli) -> RuntimeState {
    // ── 步骤 1: 解析 CLI 参数（调用方已完成，此处接收 cli 引用）

    // ── 步骤 2: 加载配置
    let overrides = cli.to_overrides();
    let mut loader = ConfigLoader::new().with_overrides(overrides.clone());
    if let Some(ref config_path) = cli.config {
        if !config_path.exists() {
            eprintln!("Error: config file not found: {}", config_path.display());
            std::process::exit(1);
        }
        loader = loader.with_global_path(Some(config_path.clone()));
    }
    let config = match loader.load() {
        Ok(cfg) => cfg,
        Err(e) => {
            eprintln!("Error: failed to load config: {e}");
            eprintln!();
            eprintln!("  [c] Continue with default config");
            eprintln!("  [q] Quit to fix the config file");
            eprintln!();
            eprint!("Choose [c/q] (default: c): ");
            let mut input = String::new();
            let choice = match std::io::stdin().read_line(&mut input) {
                Ok(_) => input.trim().to_lowercase(),
                Err(_) => String::new(),
            };
            if choice == "q" {
                std::process::exit(1);
            }
            eprintln!("Continuing with default config...");
            let mut fallback = ScodeConfig::default();
            apply_cli_overrides_to_config(&mut fallback, &overrides);
            fallback
        }
    };

    // ── 步骤 3: 初始化日志
    let log_level_str = match config.general.log_level {
        scode_config::LogLevel::Debug => "debug",
        scode_config::LogLevel::Info => "info",
        scode_config::LogLevel::Warn => "warn",
        scode_config::LogLevel::Error => "error",
    };
    let log_dir = std::path::Path::new(".scode/logs");
    if let Err(e) = init_logging(log_dir, log_level_str) {
        eprintln!("Warning: failed to init logging: {e}");
        // 日志初始化失败不致命，继续
    }

    // ── 步骤 4: 初始化 i18n
    if let Err(e) = I18n::init(&config.general.language) {
        eprintln!("Warning: failed to init i18n: {e}, falling back to defaults");
    }

    // ── 步骤 5: 创建 MessageBus
    let bus = Arc::new(MessageBus::with_default_capacity());

    // ── 步骤 6: 创建 PluginRegistry
    let mut registry = PluginRegistry::new();

    // ── 步骤 7: 注册内置插件
    //    遍历所有 provider 配置，按 provider_type 注册对应实现
    for (name, provider_config) in &config.providers {
        let provider_type = provider_config.resolve_type(name);
        match provider_type {
            "anthropic" => {
                if let Err(e) = register_anthropic(&mut registry, &config, name) {
                    warn!("Failed to register Anthropic provider '{}': {e}", name);
                }
            }
            other => {
                warn!(
                    "Unknown provider type '{}' for config '{}', skipping",
                    other, name
                );
            }
        }
    }
    //    renderer-markdown（由 scode-render crate 提供）
    // TODO: register_markdown_renderer(&mut registry) 当 spec 实现后取消注释

    // ── 步骤 8: 初始化并启动所有插件
    if let Err(e) = registry.init_all(&config) {
        warn!("Plugin init encountered errors: {e}");
        // 非致命，部分插件可能仍可用
    }
    if let Err(e) = registry.start_all() {
        warn!("Plugin start encountered errors: {e}");
    }

    // ── 步骤 9: 加载 agent.md
    let agent_md_content: Option<String> =
        match AgentMdLoader::load(&std::env::current_dir().unwrap_or_default()) {
            Ok(Some(agent_md)) => Some(agent_md.content),
            Ok(None) => None,
            Err(e) => {
                warn!("Failed to load agent.md: {e}");
                None
            }
        };

    // ── 步骤 10: 创建 ContextAssembler
    let mut context_assembler = ContextAssembler::new();
    context_assembler = context_assembler
        .with_base_prompt("You are scode, a TUI AI programming assistant.".to_string());
    if let Some(content) = agent_md_content {
        context_assembler = context_assembler.with_agent_md(content);
    }

    // ── 步骤 11: 创建 CommandRegistry + 注册内置命令
    let mut command_registry = CommandRegistry::new();
    register_builtin_commands(&mut command_registry);

    // ── 步骤 12: 创建 App 状态
    let app = App::new();

    // ── 步骤 13: 创建 Conversation
    let conversation = Conversation::new();

    // ── 其他运行时对象
    let sliding_window = SlidingWindowStrategy::new(config.context.history_size as usize);
    let message_flow = MessageFlowState::new();
    let cancel_token = CancellationToken::new();

    RuntimeState {
        config,
        bus,
        registry,
        command_registry,
        context_assembler,
        sliding_window,
        conversation,
        app,
        message_flow,
        cancel_token,
    }
}

fn apply_cli_overrides_to_config(config: &mut ScodeConfig, overrides: &ConfigOverrides) {
    if let Some(ref model) = overrides.default_model {
        config.general.default_model = model.clone();
    }
    if let Some(ref lang) = overrides.language {
        config.general.language = lang.clone();
    }
    if let Some(ref level) = overrides.log_level {
        match level.as_str() {
            "debug" => config.general.log_level = scode_config::LogLevel::Debug,
            "info" => config.general.log_level = scode_config::LogLevel::Info,
            "warn" => config.general.log_level = scode_config::LogLevel::Warn,
            "error" => config.general.log_level = scode_config::LogLevel::Error,
            _ => {}
        }
    }
    if let Some(ref theme) = overrides.theme {
        match theme.as_str() {
            "dark" => config.general.theme = scode_config::Theme::Dark,
            "light" => config.general.theme = scode_config::Theme::Light,
            "auto" => config.general.theme = scode_config::Theme::Auto,
            _ => {}
        }
    }
    if let Some(max) = overrides.max_tokens {
        config.context.max_tokens = max;
    }
}

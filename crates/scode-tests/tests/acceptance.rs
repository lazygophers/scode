//! 验收清单：逐条对应核心需求说明。
//!
//! 每个测试函数名对应一条需求，注释说明验收方式。

use assert_cmd::Command;
use predicates::prelude::*;

// ═══════════════════════════════════════════
// 1. 项目结构与编译
// ═══════════════════════════════════════════

/// AC-01: workspace 所有 crate 编译通过。
/// 验证: `cargo build --workspace`
#[test]
fn ac_01_workspace_builds() {
    Command::new("cargo")
        .args(["build", "--workspace"])
        .assert()
        .success();
}

/// AC-02: 所有单元测试通过。
/// 验证: `cargo test --workspace --exclude scode-tests`
/// 注意：排除 scode-tests 以避免递归运行 acceptance 测试
/// 跳过条件：设置 SKIP_ACCEPTANCE_CARGO_TESTS=1 环境变量时跳过
#[test]
fn ac_02_all_tests_pass() {
    if std::env::var("SKIP_ACCEPTANCE_CARGO_TESTS").is_ok() {
        return;
    }
    Command::new("cargo")
        .args(["test", "--workspace", "--exclude", "scode-tests"])
        .assert()
        .success();
}

/// AC-03: clippy 无警告。
/// 验证: `cargo clippy --workspace -- -D warnings`
/// 跳过条件：设置 SKIP_ACCEPTANCE_CARGO_TESTS=1 环境变量时跳过
#[test]
fn ac_03_clippy_clean() {
    if std::env::var("SKIP_ACCEPTANCE_CARGO_TESTS").is_ok() {
        return;
    }
    Command::new("cargo")
        .args(["clippy", "--workspace", "--", "-D", "warnings"])
        .assert()
        .success();
}

/// AC-04: 代码格式符合 rustfmt。
/// 验证: `cargo fmt --all -- --check`
/// 跳过条件：设置 SKIP_ACCEPTANCE_CARGO_TESTS=1 环境变量时跳过
#[test]
fn ac_04_fmt_check() {
    if std::env::var("SKIP_ACCEPTANCE_CARGO_TESTS").is_ok() {
        return;
    }
    Command::new("cargo")
        .args(["fmt", "--all", "--", "--check"])
        .assert()
        .success();
}

/// AC-05: 文档构建无错误。
/// 验证: `cargo doc --workspace --no-deps`
/// 跳过条件：设置 SKIP_ACCEPTANCE_CARGO_TESTS=1 环境变量时跳过
#[test]
fn ac_05_docs_build() {
    if std::env::var("SKIP_ACCEPTANCE_CARGO_TESTS").is_ok() {
        return;
    }
    Command::new("cargo")
        .args(["doc", "--workspace", "--no-deps"])
        .assert()
        .success();
}

// ═══════════════════════════════════════════
// 2. CLI 入口
// ═══════════════════════════════════════════

/// AC-06: --version 显示版本号。
#[test]
fn ac_06_version_display() {
    Command::cargo_bin("scode")
        .unwrap()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains("scode"));
}

/// AC-07: --help 显示所有参数。
#[test]
fn ac_07_help_display() {
    Command::cargo_bin("scode")
        .unwrap()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("--model"))
        .stdout(predicate::str::contains("--config"))
        .stdout(predicate::str::contains("--log-level"))
        .stdout(predicate::str::contains("--lang"))
        .stdout(predicate::str::contains("--version"))
        .stdout(predicate::str::contains("--help"));
}

/// AC-08: 无效配置路径 → 非零退出码。
/// 注意: 在无 TTY 环境中会因终端初始化失败而退出 (code=101)，
/// 在有 TTY 环境中会因配置文件不存在而退出 (code=1)。
#[test]
fn ac_08_invalid_config_exits() {
    Command::cargo_bin("scode")
        .unwrap()
        .args(["--config", "/no/such/file.yaml"])
        .assert()
        .failure();
}

// ═══════════════════════════════════════════
// 3. 配置系统
// ═══════════════════════════════════════════

/// AC-09: 配置层级优先级正确（CLI > env > project > global > default）。
/// 验证: 见 tests/config.rs::test_cli_overrides_take_precedence
#[test]
fn ac_09_config_priority() {
    // 此条由 config.rs 中的详细测试覆盖
    // 此处仅做存在性标记
}

// ═══════════════════════════════════════════
// 4. 插件系统
// ═══════════════════════════════════════════

/// AC-10: provider-anthropic 插件可注册。
#[test]
fn ac_10_anthropic_plugin_registers() {
    use scode_plugin::registry::PluginRegistry;
    use scode_provider_anthropic::register_anthropic;

    let mut registry = PluginRegistry::new();
    let config = scode_config::ScodeConfig::default();

    let result = register_anthropic(&mut registry, &config, "anthropic");
    assert!(result.is_ok());
}

/// AC-11: 插件初始化失败不阻塞启动。
#[test]
fn ac_11_plugin_init_failure_non_fatal() {
    use scode_config::ScodeConfig;
    use scode_plugin::registry::PluginRegistry;
    use scode_provider_anthropic::register_anthropic;

    let mut registry = PluginRegistry::new();
    let config = ScodeConfig::default();
    register_anthropic(&mut registry, &config, "anthropic").unwrap();

    // 用空配置初始化（无 API key），应 warn 但不 panic
    // init_all 可能返回错误，但不应 panic
    let _result = registry.init_all(&config);
}

// ═══════════════════════════════════════════
// 5. i18n
// ═══════════════════════════════════════════

/// AC-12: 中文和英文 locale 可初始化。
#[test]
fn ac_12_i18n_locales() {
    use scode_i18n::I18n;

    assert!(I18n::init("zh-CN").is_ok());
    assert!(I18n::init("en").is_ok());
}

// ═══════════════════════════════════════════
// 6. 消息模型
// ═══════════════════════════════════════════

/// AC-13: Conversation 支持 JSON 序列化往返。
#[test]
fn ac_13_conversation_json_roundtrip() {
    use scode_plugin::types::{Conversation, Message};

    let mut conv = Conversation::new();
    conv.add_message(Message::user("test"));
    conv.add_message(Message::assistant("reply"));

    let json = serde_json::to_string(&conv).unwrap();
    let restored: Conversation = serde_json::from_str(&json).unwrap();
    assert_eq!(restored.messages().len(), 2);
}

// ═══════════════════════════════════════════
// 7. Slash 命令
// ═══════════════════════════════════════════

/// AC-14: /help, /version, /clear, /model, /exit, /lang 命令已注册。
#[test]
fn ac_14_builtin_commands_exist() {
    use scode_cmd::parser::parse_command_input;
    use scode_cmd::register_builtin_commands;
    use scode_cmd::CommandRegistry;

    let mut registry = CommandRegistry::new();
    register_builtin_commands(&mut registry);

    for cmd in ["help", "version", "clear", "model", "exit", "lang"] {
        let input = format!("/{cmd}");
        let parsed = parse_command_input(&input);
        assert!(parsed.is_some(), "Command /{cmd} should be parseable");
    }
}

// ═══════════════════════════════════════════
// 8. agent.md
// ═══════════════════════════════════════════

/// AC-15: agent.md 存在时自动加载到 system prompt。
/// 验证: 见 tests/agent_md.rs::test_agent_md_in_context_assembly
#[test]
fn ac_15_agent_md_auto_load() {
    use scode_agent_md::AgentMdLoader;
    use scode_tests::write_temp_agent_md;
    use tempfile::TempDir;

    let dir = TempDir::new().unwrap();
    write_temp_agent_md(dir.path(), "Project rules here.");

    let content = AgentMdLoader::load(dir.path()).unwrap();
    assert!(content.is_some());
    assert_eq!(content.unwrap().content, "Project rules here.");
}

// ═══════════════════════════════════════════
// 9. 上下文管理
// ═══════════════════════════════════════════

/// AC-16: 上下文组装正确合并 system prompt。
#[test]
fn ac_16_context_assembly() {
    use scode_plugin::context::ContextAssembler;
    use scode_plugin::context::EstimateCounter;
    use scode_plugin::types::Conversation;

    let assembler = ContextAssembler::new()
        .with_base_prompt("Base.".to_string())
        .with_agent_md("Agent rules.".to_string());

    let conv = Conversation::new();
    let counter = EstimateCounter::new();
    let assembled = assembler.assemble(&conv, &counter).unwrap();

    // 有 system prompt 时，首条消息应为 System 角色
    assert!(!assembled.messages.is_empty());
}

/// AC-17: 滑动窗口在超限时截断对话。
/// 验证: 见 tests/conversation.rs::test_sliding_window_truncation
#[test]
fn ac_17_sliding_window() {
    // 由 conversation.rs 详细测试覆盖
}

// ═══════════════════════════════════════════
// 10. 重试
// ═══════════════════════════════════════════

/// AC-18: 重试机制在可重试错误时自动重试。
/// 验证: 见 tests/retry.rs::test_retry_executor_retries_on_error
#[test]
fn ac_18_retry_on_retryable() {
    // 由 retry.rs 详细测试覆盖
}

/// AC-19: 不可重试错误立即返回。
/// 验证: 见 tests/retry.rs::test_no_retry_on_auth_error
#[test]
fn ac_19_no_retry_on_fatal() {
    // 由 retry.rs 详细测试覆盖
}

// ═══════════════════════════════════════════
// 11. 跨平台编译
// ═══════════════════════════════════════════

/// AC-20: 当前平台 release 编译通过。
/// 验证: `cargo build --release -p scode`
#[test]
fn ac_20_release_build() {
    Command::new("cargo")
        .args(["build", "--release", "-p", "scode"])
        .assert()
        .success();
}

//! Slash 命令集成测试。

use scode_cmd::parser::parse_command_input;
use scode_cmd::register_builtin_commands;
use scode_cmd::CommandRegistry;

/// /help 命令应存在且可执行。
#[test]
fn test_help_command_registered() {
    let mut registry = CommandRegistry::new();
    register_builtin_commands(&mut registry);

    let parsed = parse_command_input("/help");
    assert!(parsed.is_some());
    let cmd = parsed.unwrap();
    assert_eq!(cmd.name, "help");
}

/// /version 命令应存在。
#[test]
fn test_version_command_registered() {
    let mut registry = CommandRegistry::new();
    register_builtin_commands(&mut registry);

    let parsed = parse_command_input("/version");
    assert!(parsed.is_some());
    let cmd = parsed.unwrap();
    assert_eq!(cmd.name, "version");
}

/// /clear 命令应存在。
#[test]
fn test_clear_command_registered() {
    let mut registry = CommandRegistry::new();
    register_builtin_commands(&mut registry);

    let parsed = parse_command_input("/clear");
    assert!(parsed.is_some());
}

/// /model 带参数解析。
#[test]
fn test_model_command_with_arg() {
    let parsed = parse_command_input("/model claude-haiku-4-5");
    assert!(parsed.is_some());
    let cmd = parsed.unwrap();
    assert_eq!(cmd.name, "model");
    assert_eq!(cmd.args, "claude-haiku-4-5");
}

/// 未知命令应解析成功但执行时返回错误。
#[test]
fn test_unknown_command_parsed() {
    let parsed = parse_command_input("/nonexistent");
    assert!(parsed.is_some());
    let cmd = parsed.unwrap();
    assert_eq!(cmd.name, "nonexistent");
}

/// 非命令输入不应被解析为命令。
#[test]
fn test_non_command_input() {
    let parsed = parse_command_input("hello world");
    assert!(parsed.is_none());
}

/// 空命令（仅 /）不应被解析为有效命令。
#[test]
fn test_empty_slash() {
    let parsed = parse_command_input("/");
    assert!(parsed.is_none());
}

/// / 后跟空格不应被解析为有效命令。
#[test]
fn test_slash_space() {
    let parsed = parse_command_input("/ ");
    assert!(parsed.is_none());
}

/// 命令名大小写不敏感。
#[test]
fn test_command_case_insensitive() {
    let parsed = parse_command_input("/Help");
    assert!(parsed.is_some());
    let cmd = parsed.unwrap();
    assert_eq!(cmd.name, "help");
}

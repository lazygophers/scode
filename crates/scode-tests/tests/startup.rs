//! 启动与退出集成测试。

use assert_cmd::Command;
use predicates::prelude::*;

/// scode --version 应正常输出版本号。
#[test]
fn test_version_flag() {
    Command::cargo_bin("scode")
        .unwrap()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains("scode"));
}

/// scode --help 应输出帮助信息，包含所有参数。
#[test]
fn test_help_flag() {
    Command::cargo_bin("scode")
        .unwrap()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("--model"))
        .stdout(predicate::str::contains("--config"))
        .stdout(predicate::str::contains("--log-level"))
        .stdout(predicate::str::contains("--lang"));
}

/// 无效参数应返回非 0 退出码。
#[test]
fn test_invalid_flag() {
    Command::cargo_bin("scode")
        .unwrap()
        .arg("--invalid-flag")
        .assert()
        .failure()
        .stderr(predicate::str::contains("error"));
}

/// 指定不存在的配置文件应报错退出。
#[test]
fn test_nonexistent_config_exits_with_error() {
    Command::cargo_bin("scode")
        .unwrap()
        .args(["--config", "/nonexistent/path/config.yaml"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Error"));
}

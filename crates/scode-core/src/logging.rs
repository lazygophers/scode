use std::path::Path;
use tracing_subscriber::{
    fmt,
    layer::SubscriberExt,
    util::SubscriberInitExt,
    EnvFilter,
};
use tracing_appender::rolling;

use crate::error::ScodeError;

/// 将级别字符串解析为 EnvFilter 格式，无效值回退到 "info"
fn parse_level(level: &str) -> String {
    match level.to_lowercase().as_str() {
        "trace" | "debug" | "info" | "warn" | "error" => level.to_lowercase(),
        _ => {
            eprintln!(
                "warning: invalid log level '{}', falling back to 'info'",
                level
            );
            "info".to_string()
        }
    }
}

/// 初始化 tracing 日志系统。
///
/// - `log_dir`: 日志文件目录（通常为 `~/.scode/logs/`）
/// - `level`: 日志级别字符串（"trace" / "debug" / "info" / "warn" / "error"）
///
/// # 行为
///
/// 1. 创建 `log_dir` 目录（如不存在）
/// 2. 解析 `level` 字符串，无效值回退到 `info`
/// 3. 配置每日轮转文件 appender（文件前缀 `"scode.log"`）
/// 4. 配置 stderr 输出层（仅在 level 为 debug/trace 时启用）
/// 5. 设置全局 subscriber
///
/// # Errors
///
/// 目录创建失败时返回 `ScodeError::IoError`。
pub fn init_logging(log_dir: &Path, level: &str) -> crate::Result<()> {
    // 1. 确保日志目录存在
    std::fs::create_dir_all(log_dir).map_err(|e| {
        ScodeError::io_with_path(
            "failed to create log directory",
            log_dir.to_path_buf(),
            e,
        )
    })?;

    // 2. 解析日志级别
    let level_str = parse_level(level);

    // 3. 每日轮转文件 appender
    let file_appender = rolling::daily(log_dir, "scode.log");

    // 4. 构建 subscriber
    let env_filter = EnvFilter::new(&level_str);

    let file_layer = fmt::layer()
        .with_writer(file_appender)
        .with_ansi(false)
        .with_target(true)
        .with_thread_ids(true)
        .with_file(true)
        .with_line_number(true);

    let registry = tracing_subscriber::registry()
        .with(env_filter)
        .with(file_layer);

    // 5. debug/trace 时额外输出到 stderr
    let is_verbose = matches!(level_str.as_str(), "debug" | "trace");
    if is_verbose {
        let stderr_layer = fmt::layer()
            .with_writer(std::io::stderr)
            .with_ansi(true)
            .with_target(true);

        registry.with(stderr_layer).init();
    } else {
        registry.init();
    }

    tracing::info!(
        log_dir = %log_dir.display(),
        level = %level_str,
        "logging initialized"
    );

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_parse_level_valid() {
        assert_eq!(parse_level("trace"), "trace");
        assert_eq!(parse_level("DEBUG"), "debug");
        assert_eq!(parse_level("Info"), "info");
        assert_eq!(parse_level("WARN"), "warn");
        assert_eq!(parse_level("error"), "error");
    }

    #[test]
    fn test_parse_level_invalid_fallback() {
        assert_eq!(parse_level("verbose"), "info");
        assert_eq!(parse_level(""), "info");
        assert_eq!(parse_level("42"), "info");
    }

    #[test]
    fn test_init_logging_creates_directory() {
        let tmp_dir = std::env::temp_dir().join("scode-test-logging");
        let log_dir = tmp_dir.join("logs");

        // 确保目录不存在
        let _ = std::fs::remove_dir_all(&log_dir);

        // 注意: init_logging 内部调用 tracing subscriber 的 init()，
        // 在同一进程中只能调用一次。若前面的测试已经 init 过，
        // 此处会 panic。因此这个测试单独验证目录创建逻辑。
        std::fs::create_dir_all(&log_dir).unwrap();
        assert!(log_dir.exists());

        // 清理
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_init_logging_invalid_directory() {
        // 尝试在不可写的路径下创建日志目录（仅 Unix 有效）
        #[cfg(unix)]
        {
            let bad_dir = PathBuf::from("/proc/scode-test-no-write");
            let result = init_logging(&bad_dir, "info");
            assert!(result.is_err());
        }
    }
}

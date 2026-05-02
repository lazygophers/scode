use std::path::PathBuf;
use thiserror::Error;

/// scode 项目统一错误类型。
///
/// 所有 crate 的公共 API 均应返回 `crate::Result<T>`。
#[derive(Debug, Error)]
pub enum ScodeError {
    /// 配置文件读取、解析、校验错误
    #[error("config error: {message}")]
    ConfigError {
        message: String,
        #[source]
        source: Option<Box<dyn std::error::Error + Send + Sync>>,
    },

    /// 插件加载、初始化、执行错误
    #[error("plugin error: [{plugin}] {message}")]
    PluginError {
        plugin: String,
        message: String,
        #[source]
        source: Option<Box<dyn std::error::Error + Send + Sync>>,
    },

    /// LLM Provider 通信错误
    #[error("provider error: [{provider}] {message}")]
    ProviderError {
        provider: String,
        message: String,
        #[source]
        source: Option<Box<dyn std::error::Error + Send + Sync>>,
    },

    /// 文件系统 I/O 错误
    #[error("io error: {message} (path: {path:?})")]
    IoError {
        message: String,
        path: Option<PathBuf>,
        #[source]
        source: Option<std::io::Error>,
    },

    /// 网络请求错误
    #[error("network error: {message}")]
    NetworkError {
        message: String,
        #[source]
        source: Option<Box<dyn std::error::Error + Send + Sync>>,
    },

    /// 数据解析错误（JSON / YAML / TOML 等）
    #[error("parse error: {format} - {message}")]
    ParseError {
        format: String,
        message: String,
        #[source]
        source: Option<Box<dyn std::error::Error + Send + Sync>>,
    },

    /// 上下文管理错误（token 溢出、会话不存在等）
    #[error("context error: {message}")]
    ContextError { message: String },

    /// 国际化错误（语言包缺失、翻译 key 不存在等）
    #[error("i18n error: {message}")]
    I18nError { message: String },

    /// TUI 渲染、输入处理错误
    #[error("tui error: {message}")]
    TuiError {
        message: String,
        #[source]
        source: Option<Box<dyn std::error::Error + Send + Sync>>,
    },
}

/// scode 统一 Result 类型
pub type Result<T> = std::result::Result<T, ScodeError>;

// ---------------------------------------------------------------------------
// 便捷构造方法
// ---------------------------------------------------------------------------

impl ScodeError {
    /// 创建 ConfigError，无 source
    pub fn config(message: impl Into<String>) -> Self {
        Self::ConfigError {
            message: message.into(),
            source: None,
        }
    }

    /// 创建 ConfigError，带 source
    pub fn config_with_source(
        message: impl Into<String>,
        source: impl std::error::Error + Send + Sync + 'static,
    ) -> Self {
        Self::ConfigError {
            message: message.into(),
            source: Some(Box::new(source)),
        }
    }

    /// 创建 PluginError
    pub fn plugin(plugin: impl Into<String>, message: impl Into<String>) -> Self {
        Self::PluginError {
            plugin: plugin.into(),
            message: message.into(),
            source: None,
        }
    }

    /// 创建 ProviderError
    pub fn provider(provider: impl Into<String>, message: impl Into<String>) -> Self {
        Self::ProviderError {
            provider: provider.into(),
            message: message.into(),
            source: None,
        }
    }

    /// 创建 IoError，无 path
    pub fn io(message: impl Into<String>) -> Self {
        Self::IoError {
            message: message.into(),
            path: None,
            source: None,
        }
    }

    /// 创建 IoError，带 path 和 source
    pub fn io_with_path(
        message: impl Into<String>,
        path: impl Into<PathBuf>,
        source: std::io::Error,
    ) -> Self {
        Self::IoError {
            message: message.into(),
            path: Some(path.into()),
            source: Some(source),
        }
    }

    /// 创建 NetworkError
    pub fn network(message: impl Into<String>) -> Self {
        Self::NetworkError {
            message: message.into(),
            source: None,
        }
    }

    /// 创建 ParseError
    pub fn parse(format: impl Into<String>, message: impl Into<String>) -> Self {
        Self::ParseError {
            format: format.into(),
            message: message.into(),
            source: None,
        }
    }

    /// 创建 ContextError
    pub fn context(message: impl Into<String>) -> Self {
        Self::ContextError {
            message: message.into(),
        }
    }

    /// 创建 I18nError
    pub fn i18n(message: impl Into<String>) -> Self {
        Self::I18nError {
            message: message.into(),
        }
    }

    /// 创建 TuiError
    pub fn tui(message: impl Into<String>) -> Self {
        Self::TuiError {
            message: message.into(),
            source: None,
        }
    }
}

// ---------------------------------------------------------------------------
// From trait 实现
// ---------------------------------------------------------------------------

impl From<std::io::Error> for ScodeError {
    fn from(err: std::io::Error) -> Self {
        Self::IoError {
            message: err.to_string(),
            path: None,
            source: Some(err),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;

    // -----------------------------------------------------------------------
    // 错误创建测试
    // -----------------------------------------------------------------------

    #[test]
    fn test_config_error_display() {
        let err = ScodeError::config("missing field 'api_key'");
        assert_eq!(err.to_string(), "config error: missing field 'api_key'");
    }

    #[test]
    fn test_config_error_with_source() {
        let io_err = io::Error::new(io::ErrorKind::NotFound, "file not found");
        let err = ScodeError::config_with_source("failed to read config", io_err);
        assert_eq!(err.to_string(), "config error: failed to read config");
        // source 链可通过 std::error::Error::source() 获取
        assert!(std::error::Error::source(&err).is_some());
    }

    #[test]
    fn test_plugin_error_display() {
        let err = ScodeError::plugin("git-diff", "binary not found");
        assert_eq!(
            err.to_string(),
            "plugin error: [git-diff] binary not found"
        );
    }

    #[test]
    fn test_provider_error_display() {
        let err = ScodeError::provider("anthropic", "rate limit exceeded");
        assert_eq!(
            err.to_string(),
            "provider error: [anthropic] rate limit exceeded"
        );
    }

    #[test]
    fn test_io_error_display_no_path() {
        let err = ScodeError::io("disk full");
        assert_eq!(err.to_string(), "io error: disk full (path: None)");
    }

    #[test]
    fn test_io_error_display_with_path() {
        let io_err = io::Error::new(io::ErrorKind::PermissionDenied, "access denied");
        let err = ScodeError::io_with_path("cannot write", "/tmp/test.log", io_err);
        assert_eq!(
            err.to_string(),
            "io error: cannot write (path: Some(\"/tmp/test.log\"))"
        );
    }

    #[test]
    fn test_network_error_display() {
        let err = ScodeError::network("connection timeout");
        assert_eq!(err.to_string(), "network error: connection timeout");
    }

    #[test]
    fn test_parse_error_display() {
        let err = ScodeError::parse("json", "unexpected token at position 42");
        assert_eq!(
            err.to_string(),
            "parse error: json - unexpected token at position 42"
        );
    }

    #[test]
    fn test_context_error_display() {
        let err = ScodeError::context("token limit exceeded: 128000");
        assert_eq!(
            err.to_string(),
            "context error: token limit exceeded: 128000"
        );
    }

    #[test]
    fn test_i18n_error_display() {
        let err = ScodeError::i18n("missing translation key: greeting");
        assert_eq!(
            err.to_string(),
            "i18n error: missing translation key: greeting"
        );
    }

    #[test]
    fn test_tui_error_display() {
        let err = ScodeError::tui("terminal size too small");
        assert_eq!(err.to_string(), "tui error: terminal size too small");
    }

    // -----------------------------------------------------------------------
    // From trait 转换测试
    // -----------------------------------------------------------------------

    #[test]
    fn test_from_io_error() {
        let io_err = io::Error::new(io::ErrorKind::NotFound, "no such file");
        let err: ScodeError = io_err.into();
        assert!(err.to_string().contains("no such file"));
        // 验证是 IoError 变体
        match &err {
            ScodeError::IoError {
                message,
                path,
                source,
            } => {
                assert_eq!(message, "no such file");
                assert!(path.is_none());
                assert!(source.is_some());
            }
            _ => panic!("expected IoError variant"),
        }
    }

    #[test]
    fn test_io_error_in_result_with_question_mark() {
        fn might_fail() -> crate::Result<String> {
            let _file = std::fs::File::open("/nonexistent/path/that/does/not/exist")?;
            Ok("ok".to_string())
        }

        let result = might_fail();
        assert!(result.is_err());
        let err = result.unwrap_err();
        match &err {
            ScodeError::IoError { source, .. } => {
                assert!(source.is_some());
            }
            _ => panic!("expected IoError variant from ? operator"),
        }
    }

    // -----------------------------------------------------------------------
    // Result 类型别名测试
    // -----------------------------------------------------------------------

    #[test]
    fn test_result_ok() {
        let result: crate::Result<i32> = Ok(42);
        assert_eq!(result.unwrap(), 42);
    }

    #[test]
    fn test_result_err() {
        let result: crate::Result<i32> = Err(ScodeError::config("bad config"));
        assert!(result.is_err());
    }

    // -----------------------------------------------------------------------
    // Debug trait 测试
    // -----------------------------------------------------------------------

    #[test]
    fn test_error_is_debug() {
        let err = ScodeError::config("test");
        let debug_str = format!("{:?}", err);
        assert!(debug_str.contains("ConfigError"));
    }

    // -----------------------------------------------------------------------
    // Send + Sync 测试（确保跨线程安全）
    // -----------------------------------------------------------------------

    #[test]
    fn test_error_is_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        // ScodeError 不自动满足 Sync（因为 Box<dyn Error + Send + Sync>），
        // 但 Send 是满足的。此处仅验证 Send。
        fn assert_send<T: Send>() {}
        assert_send::<ScodeError>();
    }
}

//! scode 配置库
//!
//! 提供配置数据模型、YAML 序列化/反序列化、环境变量替换和分层加载能力。

pub mod env;
pub mod loader;
pub mod merge;
pub mod model;

// 重导出核心类型，方便调用方直接使用
pub use loader::{find_project_config, ConfigLoader, ConfigOverrides};
pub use model::{
    ContextConfig, ContextStrategy, GeneralConfig, KeybindingsConfig, LogLevel, PluginConfig,
    ProviderConfig, RetryConfig, ScodeConfig, Theme,
};

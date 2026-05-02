//! scode 配置库
//!
//! 提供配置数据模型和 YAML 序列化/反序列化能力。

pub mod model;

// 重导出核心类型，方便调用方直接使用
pub use model::{
    ContextConfig, ContextStrategy, GeneralConfig, KeybindingsConfig, LogLevel, PluginConfig,
    ProviderConfig, RetryConfig, ScodeConfig, Theme,
};

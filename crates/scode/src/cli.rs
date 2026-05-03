// crates/scode/src/cli.rs

use clap::Parser;
use scode_config::ConfigOverrides;
use std::path::PathBuf;

/// scode — TUI AI 编程助手
#[derive(Parser, Debug)]
#[command(name = "scode", version = env!("SCODE_VERSION"), about)]
pub struct Cli {
    /// 覆盖默认模型（格式: provider/model，如 anthropic/claude-sonnet-4-6）
    #[arg(short, long, value_name = "PROVIDER/MODEL")]
    pub model: Option<String>,

    /// 指定配置文件路径
    #[arg(short, long, value_name = "PATH")]
    pub config: Option<PathBuf>,

    /// 覆盖日志级别 [debug|info|warn|error]
    #[arg(short, long, value_name = "LEVEL")]
    pub log_level: Option<String>,

    /// 覆盖界面语言
    #[arg(long, value_name = "LOCALE")]
    pub lang: Option<String>,
}

impl Cli {
    /// 转换为 ConfigOverrides（用于 scode-config::ConfigLoader）
    pub fn to_overrides(&self) -> ConfigOverrides {
        ConfigOverrides {
            log_level: self.log_level.clone(),
            default_model: self.model.clone(),
            language: self.lang.clone(),
            theme: None,
            max_tokens: None,
        }
    }
}

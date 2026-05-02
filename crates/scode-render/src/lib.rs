//! scode-render: Markdown 渲染与语法高亮
//!
//! 提供 Markdown 内容的渲染能力，包括:
//! - 围栏代码块语法高亮（syntect）
//! - 行内 Markdown 格式（粗体、斜体、代码、链接等）
//! - 表格渲染（列对齐）
//! - RGB → ANSI 256 色码转换
//!
//! 实现 `scode_plugin::traits::Renderer` trait。

pub mod color;
pub mod highlight;
pub mod inline;
pub mod markdown;
pub mod table;

pub use color::{rgb_to_ansi256, syntect_color_to_ansi256};
pub use markdown::MarkdownRenderer;

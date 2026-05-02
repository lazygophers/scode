//! Markdown rendering with syntax highlighting
//!
//! 实现 spec 06 定义的 `Plugin` + `Renderer` trait，
//! 提供 Markdown 围栏代码块的语法高亮渲染。

pub mod color;
pub mod highlight;
pub mod markdown;

pub use color::{rgb_to_ansi256, syntect_color_to_ansi256};
pub use markdown::MarkdownRenderer;

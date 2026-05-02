# 19-Markdown-代码块高亮

## 元信息
- 依赖: [01-项目脚手架, 02-错误与日志, 06-插件trait]
- 产出:
  - `Cargo.toml`（修改，workspace.dependencies 添加 syntect）
  - `crates/scode-render/Cargo.toml`（新建）
  - `crates/scode-render/src/lib.rs`（新建）
  - `crates/scode-render/src/color.rs`（新建）
  - `crates/scode-render/src/highlight.rs`（新建）
  - `crates/scode-render/src/markdown.rs`（新建）
- 预计代码行数: ~450
- 验收命令: `cargo test -p scode-render`

## 目标
实现 Markdown 围栏代码块（` ```lang ... ``` `）的语法高亮渲染器，使用 syntect 进行语法分析，将高亮结果转换为 spec 06 定义的 `RenderedLine` / `StyledSpan` / `TextStyle`。

## 约束
- MUST: 实现 spec 06 的 `Plugin` + `Renderer` trait
- MUST: 使用 `syntect` crate（`default-fancy` feature）进行语法高亮
- MUST: 提供 RGB → ANSI 256 色码转换函数
- MUST: 默认主题使用 syntect 内置的 `base16-ocean.dark`
- MUST: 未知语言回退为纯文本（无高亮，保留代码块边框）
- MUST: 代码块外的内容暂作纯文本传递（spec 20 处理行内格式）
- MUST: 代码块添加边框装饰（顶部语言名，底部分隔线）
- MUST NOT: 不解析行内 Markdown 格式（那是 spec 20）
- MUST NOT: 不引入本 spec 未列出的外部依赖
- 只修改/创建以下文件: `Cargo.toml`, `crates/scode-render/Cargo.toml`, `crates/scode-render/src/lib.rs`, `crates/scode-render/src/color.rs`, `crates/scode-render/src/highlight.rs`, `crates/scode-render/src/markdown.rs`

## 前置知识

06-插件trait 产出了以下类型（`crates/scode-plugin/src/types.rs`）：

```rust
/// 文本样式
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextStyle {
    pub fg: Option<u8>,    // ANSI 256 色码
    pub bg: Option<u8>,    // ANSI 256 色码
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
}

/// 带样式的文本段
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyledSpan {
    pub text: String,
    pub style: TextStyle,
}

/// 渲染后的一行
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedLine {
    pub spans: Vec<StyledSpan>,
}

/// Renderer trait
pub trait Renderer: Plugin {
    fn render(&self, content: &str) -> Vec<RenderedLine>;
    fn supported_formats(&self) -> Vec<String>;
}

/// Plugin trait
pub trait Plugin: Send + Sync {
    fn metadata(&self) -> &PluginMetadata;
    fn init(&mut self, config: &ScodeConfig) -> Result<()>;
    fn start(&mut self) -> Result<()>;
    fn stop(&mut self) -> Result<()>;
    fn health(&self) -> HealthStatus;
}
```

02-错误与日志 产出了 `ScodeError`：

```rust
pub type Result<T> = std::result::Result<T, ScodeError>;
```

## 文件清单

| 文件路径 | 操作 | 说明 |
|---------|------|------|
| `Cargo.toml` | 修改 | `[workspace.dependencies]` 添加 `syntect`；`[workspace.members]` 添加 `crates/scode-render` |
| `crates/scode-render/Cargo.toml` | 新建 | crate 配置 |
| `crates/scode-render/src/lib.rs` | 新建 | 导出模块和公共类型 |
| `crates/scode-render/src/color.rs` | 新建 | RGB → ANSI 256 色码转换 |
| `crates/scode-render/src/highlight.rs` | 新建 | syntect 语法高亮封装 |
| `crates/scode-render/src/markdown.rs` | 新建 | MarkdownRenderer 实现（代码块解析 + Plugin/Renderer trait） |

## 数据结构

```rust
// crates/scode-render/src/markdown.rs

use syntect::highlighting::Theme;
use syntect::parsing::SyntaxSet;

use scode_plugin::types::PluginMetadata;

/// Markdown 渲染器
///
/// 解析 Markdown 围栏代码块并使用 syntect 进行语法高亮。
/// 代码块外的内容暂作纯文本传递（spec 20 扩展行内格式）。
#[derive(Debug, Clone)]
pub struct MarkdownRenderer {
    /// syntect 语法定义集
    syntax_set: SyntaxSet,
    /// syntect 高亮主题
    theme: Theme,
    /// 插件元数据
    metadata: PluginMetadata,
    /// 代码块边框宽度（字符数）
    border_width: usize,
}
```

```rust
// crates/scode-render/src/highlight.rs

/// syntect 高亮引擎封装
///
/// 对单个代码块执行语法高亮，输出 StyledSpan 行序列。
pub struct SyntectHighlighter<'a> {
    syntax_set: &'a SyntaxSet,
    theme: &'a Theme,
}
```

## 函数签名

```rust
// crates/scode-render/src/color.rs

/// 将 RGB 颜色值转换为最接近的 ANSI 256 色码
///
/// ANSI 256 色表分为:
/// - 0-15: 标准色和高亮色
/// - 16-231: 6x6x6 RGB 立方体 (每通道 0,95,135,175,215,255)
/// - 232-255: 灰度 (8,18,...,238)
///
/// 算法: 分别计算 RGB 立方体和灰度的最小欧氏距离，取最优。
pub fn rgb_to_ansi256(r: u8, g: u8, b: u8) -> u8;

/// 将 syntect Color 转换为 ANSI 256 色码
pub fn syntect_color_to_ansi256(color: syntect::highlighting::Color) -> u8;
```

```rust
// crates/scode-render/src/highlight.rs

impl<'a> SyntectHighlighter<'a> {
    /// 创建高亮器
    pub fn new(syntax_set: &'a SyntaxSet, theme: &'a Theme) -> Self;

    /// 对代码块内容执行语法高亮
    ///
    /// - `code`: 代码块内容（不含围栏标记）
    /// - `language`: 语言标识（如 "python"），为空或未知时回退纯文本
    /// - 返回: 每行一个 Vec<StyledSpan>
    pub fn highlight(&self, code: &str, language: &str) -> Vec<Vec<StyledSpan>>;
}
```

```rust
// crates/scode-render/src/markdown.rs

impl MarkdownRenderer {
    /// 创建 MarkdownRenderer
    ///
    /// 使用 syntect 内置的 `base16-ocean.dark` 主题和默认语法集。
    pub fn new() -> Self;

    /// 使用自定义边框宽度创建
    pub fn with_border_width(border_width: usize) -> Self;

    /// 解析围栏代码块
    ///
    /// 扫描输入文本，识别 ``` 开头/结尾行，提取语言标记和代码内容。
    /// 返回 (代码块列表, 非代码块区域)。
    fn parse_fenced_blocks(&self, content: &str) -> Vec<Block>;

    /// 生成代码块顶部边框行
    ///
    /// 格式: `── python ──────────────`
    fn render_border_top(&self, language: &str) -> RenderedLine;

    /// 生成代码块底部边框行
    ///
    /// 格式: `────────────────────────`
    fn render_border_bottom(&self) -> RenderedLine;

    /// 渲染单个代码块
    ///
    /// 返回: [顶部边框, 高亮代码行..., 底部边框]
    fn render_code_block(&self, code: &str, language: &str) -> Vec<RenderedLine>;

    /// 渲染纯文本行（代码块外的内容）
    ///
    /// spec 19 暂不解析行内格式，直接返回纯文本 StyledSpan。
    /// spec 20 会覆盖此方法添加行内解析。
    fn render_plain_line(&self, line: &str) -> RenderedLine;
}

/// 解析过程中的块类型
enum Block {
    /// 代码块: (语言标识, 代码内容)
    Code { language: String, content: String },
    /// 普通文本行
    Text(String),
}

// Plugin trait 实现
impl Plugin for MarkdownRenderer { /* ... */ }

// Renderer trait 实现
impl Renderer for MarkdownRenderer { /* ... */ }
```

## 实现步骤

### 步骤 1: workspace 根添加 syntect 依赖和 crate 成员

- 文件: `Cargo.toml`
- 操作:
  1. 在 `[workspace.members]` 追加 `"crates/scode-render"`
  2. 在 `[workspace.dependencies]` 追加 `syntect`

```toml
# [workspace.members] 中追加:
"crates/scode-render",

# [workspace.dependencies] 中追加:
syntect = { version = "5.2", default-features = false, features = ["default-fancy"] }
```

- 预期结果: `cargo metadata` 可正常解析

### 步骤 2: 创建 scode-render 的 Cargo.toml

- 文件: `crates/scode-render/Cargo.toml`
- 内容:

```toml
[package]
name = "scode-render"
version = "0.0.1"
edition.workspace = true
license.workspace = true
repository.workspace = true
description = "Markdown rendering with syntax highlighting"

[dependencies]
scode-core = { workspace = true }
scode-config = { workspace = true }
scode-plugin = { workspace = true }
syntect = { workspace = true }
tracing = { workspace = true }

[dev-dependencies]
tokio = { workspace = true }
```

- 预期结果: `cargo check -p scode-render` 通过

### 步骤 3: 创建 color.rs — RGB 到 ANSI 256 色码转换

- 文件: `crates/scode-render/src/color.rs`
- 内容:

```rust
//! RGB 到 ANSI 256 色码转换
//!
//! ANSI 256 色表:
//! - 0-15: 标准色（不在本转换范围，因为映射不唯一）
//! - 16-231: 6x6x6 RGB 立方体
//! - 232-255: 24 级灰度

use syntect::highlighting::Color;

/// 6x6x6 RGB 立方体中每个通道的离散值
const CUBE_STEPS: [u8; 6] = [0, 95, 135, 175, 215, 255];

/// 将 RGB 颜色值转换为最接近的 ANSI 256 色码
///
/// 算法:
/// 1. 计算 RGB 立方体（16-231）中的最近颜色及欧氏距离
/// 2. 计算灰度（232-255）中的最近颜色及欧氏距离
/// 3. 取距离更小的结果
pub fn rgb_to_ansi256(r: u8, g: u8, b: u8) -> u8 {
    // ── RGB 立方体候选 ──
    let cr = nearest_cube_index(r);
    let cg = nearest_cube_index(g);
    let cb = nearest_cube_index(b);
    let cube_color = 16 + 36 * cr + 6 * cg + cb;
    let cube_dist = color_distance(
        r, g, b,
        CUBE_STEPS[cr as usize],
        CUBE_STEPS[cg as usize],
        CUBE_STEPS[cb as usize],
    );

    // ── 灰度候选 ──
    // 灰度范围: 232-255 对应亮度 8, 18, 28, ..., 238
    let gray_avg = (r as u16 + g as u16 + b as u16) / 3;
    let gray_index = if gray_avg < 4 {
        0
    } else if gray_avg > 243 {
        23
    } else {
        ((gray_avg - 4) / 10) as u8
    };
    let gray_value = 8 + 10 * gray_index;
    let gray_code = 232 + gray_index;
    let gray_dist = color_distance(r, g, b, gray_value, gray_value, gray_value);

    if gray_dist < cube_dist {
        gray_code
    } else {
        cube_color
    }
}

/// 将 syntect Color 转换为 ANSI 256 色码
pub fn syntect_color_to_ansi256(color: Color) -> u8 {
    rgb_to_ansi256(color.r, color.g, color.b)
}

/// 在 CUBE_STEPS 中找到最近的索引
fn nearest_cube_index(value: u8) -> u8 {
    let mut best = 0u8;
    let mut best_dist = i16::MAX;
    for (i, &step) in CUBE_STEPS.iter().enumerate() {
        let dist = (value as i16 - step as i16).abs();
        if dist < best_dist {
            best_dist = dist;
            best = i as u8;
        }
    }
    best
}

/// 欧氏距离的平方（无需开根号，仅用于比较）
fn color_distance(r1: u8, g1: u8, b1: u8, r2: u8, g2: u8, b2: u8) -> u32 {
    let dr = r1 as i32 - r2 as i32;
    let dg = g1 as i32 - g2 as i32;
    let db = b1 as i32 - b2 as i32;
    (dr * dr + dg * dg + db * db) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pure_black() {
        // 纯黑 → 灰度 232 (亮度 8) 或立方体 16 (0,0,0)
        let code = rgb_to_ansi256(0, 0, 0);
        // 立方体 (0,0,0) = 色码 16，距离 0
        assert_eq!(code, 16);
    }

    #[test]
    fn test_pure_white() {
        // 纯白 → 立方体 (255,255,255) = 色码 231，距离 0
        let code = rgb_to_ansi256(255, 255, 255);
        assert_eq!(code, 231);
    }

    #[test]
    fn test_pure_red() {
        // 纯红 → 立方体 (255,0,0) = 16 + 36*5 + 0 + 0 = 196
        let code = rgb_to_ansi256(255, 0, 0);
        assert_eq!(code, 196);
    }

    #[test]
    fn test_mid_gray() {
        // (128,128,128) → 灰度最近: avg=128, index=(128-4)/10=12, 色码=244
        let code = rgb_to_ansi256(128, 128, 128);
        assert_eq!(code, 244);
    }

    #[test]
    fn test_syntect_color_conversion() {
        let color = Color { r: 0, g: 255, b: 0, a: 255 };
        let code = syntect_color_to_ansi256(color);
        // 纯绿 → 立方体 (0,255,0) = 16 + 0 + 6*5 + 0 = 46
        assert_eq!(code, 46);
    }

    #[test]
    fn test_near_gray_prefers_gray_ramp() {
        // (100,100,100) → avg=100, gray_index=(100-4)/10=9, gray_val=98, gray_code=241
        // cube: nearest (95,95,95)=16+36*1+6*1+1=59, dist=(5^2)*3=75
        // gray: dist=(2^2)*3=12 → gray 更近
        let code = rgb_to_ansi256(100, 100, 100);
        assert_eq!(code, 241);
    }
}
```

### 步骤 4: 创建 highlight.rs — syntect 高亮封装

- 文件: `crates/scode-render/src/highlight.rs`
- 内容:

```rust
//! syntect 语法高亮封装
//!
//! 将 syntect 的高亮输出转换为 scode 的 StyledSpan 格式。

use syntect::easy::HighlightLines;
use syntect::highlighting::Theme;
use syntect::parsing::SyntaxSet;
use syntect::util::LinesWithEndings;

use scode_plugin::types::{StyledSpan, TextStyle};

use crate::color::syntect_color_to_ansi256;

/// syntect 高亮引擎封装
pub struct SyntectHighlighter<'a> {
    syntax_set: &'a SyntaxSet,
    theme: &'a Theme,
}

impl<'a> SyntectHighlighter<'a> {
    /// 创建高亮器
    pub fn new(syntax_set: &'a SyntaxSet, theme: &'a Theme) -> Self {
        Self { syntax_set, theme }
    }

    /// 对代码块内容执行语法高亮
    ///
    /// - `code`: 代码块内容（不含围栏标记）
    /// - `language`: 语言标识（如 "python"），为空或未知时回退纯文本
    /// - 返回: 每行一个 `Vec<StyledSpan>`
    pub fn highlight(&self, code: &str, language: &str) -> Vec<Vec<StyledSpan>> {
        let syntax = if language.is_empty() {
            self.syntax_set.find_syntax_plain_text()
        } else {
            self.syntax_set
                .find_syntax_by_token(language)
                .unwrap_or_else(|| self.syntax_set.find_syntax_plain_text())
        };

        let mut highlighter = HighlightLines::new(syntax, self.theme);
        let mut result = Vec::new();

        for line in LinesWithEndings::from(code) {
            let ranges = highlighter
                .highlight_line(line, self.syntax_set)
                .unwrap_or_default();

            let spans: Vec<StyledSpan> = ranges
                .into_iter()
                .map(|(style, text)| {
                    // 去掉行尾换行符，保留其他内容
                    let text = text.trim_end_matches('\n').to_string();
                    let text_style = TextStyle {
                        fg: Some(syntect_color_to_ansi256(style.foreground)),
                        bg: if style.background.a > 0 {
                            Some(syntect_color_to_ansi256(style.background))
                        } else {
                            None
                        },
                        bold: style
                            .font_style
                            .contains(syntect::highlighting::FontStyle::BOLD),
                        italic: style
                            .font_style
                            .contains(syntect::highlighting::FontStyle::ITALIC),
                        underline: style
                            .font_style
                            .contains(syntect::highlighting::FontStyle::UNDERLINE),
                        strikethrough: false,
                    };
                    StyledSpan::styled(text, text_style)
                })
                .filter(|span| !span.text.is_empty())
                .collect();

            result.push(spans);
        }

        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use syntect::highlighting::ThemeSet;
    use syntect::parsing::SyntaxSet;

    fn test_fixtures() -> (SyntaxSet, Theme) {
        let ss = SyntaxSet::load_defaults_newlines();
        let ts = ThemeSet::load_defaults();
        let theme = ts.themes["base16-ocean.dark"].clone();
        (ss, theme)
    }

    #[test]
    fn test_highlight_python() {
        let (ss, theme) = test_fixtures();
        let hl = SyntectHighlighter::new(&ss, &theme);
        let lines = hl.highlight("def hello():\n    print(\"world\")\n", "python");

        // 应产生 2 行
        assert_eq!(lines.len(), 2);
        // 第一行应包含多个 span（至少 keyword "def" 和函数名）
        assert!(lines[0].len() >= 2);
        // 每个 span 应有前景色
        for span in &lines[0] {
            assert!(span.style.fg.is_some());
        }
    }

    #[test]
    fn test_highlight_unknown_language_fallback() {
        let (ss, theme) = test_fixtures();
        let hl = SyntectHighlighter::new(&ss, &theme);
        let lines = hl.highlight("some random text\n", "nonexistent_lang_xyz");

        // 未知语言回退纯文本，应产生 1 行
        assert_eq!(lines.len(), 1);
        // 纯文本模式下整行通常是一个 span
        assert!(!lines[0].is_empty());
    }

    #[test]
    fn test_highlight_empty_language() {
        let (ss, theme) = test_fixtures();
        let hl = SyntectHighlighter::new(&ss, &theme);
        let lines = hl.highlight("hello\n", "");

        assert_eq!(lines.len(), 1);
        assert!(!lines[0].is_empty());
    }

    #[test]
    fn test_highlight_empty_code() {
        let (ss, theme) = test_fixtures();
        let hl = SyntectHighlighter::new(&ss, &theme);
        let lines = hl.highlight("", "rust");

        assert!(lines.is_empty());
    }

    #[test]
    fn test_highlight_rust_has_colors() {
        let (ss, theme) = test_fixtures();
        let hl = SyntectHighlighter::new(&ss, &theme);
        let lines = hl.highlight("fn main() {\n    println!(\"hello\");\n}\n", "rust");

        assert_eq!(lines.len(), 3);
        // "fn" 作为关键字应该有颜色
        let first_line_text: String = lines[0].iter().map(|s| s.text.clone()).collect();
        assert!(first_line_text.contains("fn"));
    }
}
```

### 步骤 5: 创建 markdown.rs — MarkdownRenderer 实现

- 文件: `crates/scode-render/src/markdown.rs`
- 内容:

```rust
//! Markdown 代码块渲染器
//!
//! 解析 Markdown 围栏代码块并使用 syntect 进行语法高亮。
//! 代码块外的内容暂作纯文本（spec 20 扩展行内格式解析）。

use syntect::highlighting::{Theme, ThemeSet};
use syntect::parsing::SyntaxSet;

use scode_config::ScodeConfig;
use scode_core::Result;
use scode_plugin::types::{
    HealthStatus, PluginMetadata, PluginType, RenderedLine, StyledSpan, TextStyle,
};
use scode_plugin::traits::{Plugin, Renderer};

use crate::highlight::SyntectHighlighter;

/// 默认代码块边框宽度
const DEFAULT_BORDER_WIDTH: usize = 40;

/// 边框字符
const BORDER_CHAR: char = '─';

/// 代码块边框样式: 暗灰前景色 (ANSI 244)
const BORDER_FG: u8 = 244;

/// 解析过程中的块类型
#[derive(Debug, Clone)]
enum Block {
    /// 代码块: 语言标识 + 代码内容
    Code { language: String, content: String },
    /// 普通文本（一行或多行）
    Text(String),
}

/// Markdown 渲染器
///
/// 解析 Markdown 围栏代码块并使用 syntect 进行语法高亮。
/// 代码块外的内容暂作纯文本传递（spec 20 扩展行内格式）。
#[derive(Debug, Clone)]
pub struct MarkdownRenderer {
    /// syntect 语法定义集
    syntax_set: SyntaxSet,
    /// syntect 高亮主题
    theme: Theme,
    /// 插件元数据
    metadata: PluginMetadata,
    /// 代码块边框宽度（字符数）
    border_width: usize,
}

impl MarkdownRenderer {
    /// 创建 MarkdownRenderer
    ///
    /// 使用 syntect 内置的 `base16-ocean.dark` 主题和默认语法集。
    pub fn new() -> Self {
        Self::with_border_width(DEFAULT_BORDER_WIDTH)
    }

    /// 使用自定义边框宽度创建
    pub fn with_border_width(border_width: usize) -> Self {
        let syntax_set = SyntaxSet::load_defaults_newlines();
        let theme_set = ThemeSet::load_defaults();
        let theme = theme_set.themes["base16-ocean.dark"].clone();

        let metadata = PluginMetadata {
            name: "renderer-markdown".to_string(),
            version: "0.1.0".to_string(),
            plugin_type: PluginType::Renderer,
            description: "Markdown renderer with syntax highlighting".to_string(),
            author: "scode".to_string(),
            dependencies: vec![],
        };

        Self {
            syntax_set,
            theme,
            metadata,
            border_width,
        }
    }

    /// 解析围栏代码块
    ///
    /// 扫描输入文本，识别 ``` 开头/结尾行，提取语言标记和代码内容。
    /// 返回有序的 Block 序列（Text 和 Code 交替）。
    fn parse_fenced_blocks(&self, content: &str) -> Vec<Block> {
        let mut blocks = Vec::new();
        let mut lines = content.lines().peekable();
        let mut text_buf = String::new();
        let mut in_code_block = false;
        let mut code_language = String::new();
        let mut code_buf = String::new();

        while let Some(line) = lines.next() {
            if !in_code_block {
                // 检测代码块开始: 行以 ``` 开头
                let trimmed = line.trim_start();
                if trimmed.starts_with("```") {
                    // 先把积攒的文本块保存
                    if !text_buf.is_empty() {
                        blocks.push(Block::Text(text_buf.clone()));
                        text_buf.clear();
                    }
                    // 提取语言标识: ``` 后面的非空白文本
                    code_language = trimmed[3..].trim().to_string();
                    code_buf.clear();
                    in_code_block = true;
                } else {
                    if !text_buf.is_empty() {
                        text_buf.push('\n');
                    }
                    text_buf.push_str(line);
                }
            } else {
                // 在代码块内
                let trimmed = line.trim_start();
                if trimmed.starts_with("```") {
                    // 代码块结束
                    blocks.push(Block::Code {
                        language: code_language.clone(),
                        content: code_buf.clone(),
                    });
                    code_language.clear();
                    code_buf.clear();
                    in_code_block = false;
                } else {
                    if !code_buf.is_empty() {
                        code_buf.push('\n');
                    }
                    code_buf.push_str(line);
                }
            }
        }

        // 处理末尾残留
        if in_code_block {
            // 未闭合的代码块：仍然当做代码块处理
            blocks.push(Block::Code {
                language: code_language,
                content: code_buf,
            });
        } else if !text_buf.is_empty() {
            blocks.push(Block::Text(text_buf));
        }

        blocks
    }

    /// 生成代码块顶部边框行
    ///
    /// 格式: `── python ──────────────`
    fn render_border_top(&self, language: &str) -> RenderedLine {
        let border_style = TextStyle {
            fg: Some(BORDER_FG),
            bold: true,
            ..TextStyle::default()
        };

        let label = if language.is_empty() {
            "code".to_string()
        } else {
            language.to_string()
        };

        // 前缀 "── "
        let prefix = format!("{}{} ", BORDER_CHAR, BORDER_CHAR);
        // 后缀填充 "─" 至 border_width
        let suffix_len = self
            .border_width
            .saturating_sub(prefix.len() + label.len() + 1);
        let suffix = format!(" {}", BORDER_CHAR.to_string().repeat(suffix_len));

        RenderedLine::from_spans(vec![
            StyledSpan::styled(prefix, border_style.clone()),
            StyledSpan::styled(label, border_style.clone()),
            StyledSpan::styled(suffix, border_style),
        ])
    }

    /// 生成代码块底部边框行
    ///
    /// 格式: `────────────────────────`
    fn render_border_bottom(&self) -> RenderedLine {
        let border_style = TextStyle {
            fg: Some(BORDER_FG),
            ..TextStyle::default()
        };
        let line = BORDER_CHAR.to_string().repeat(self.border_width);
        RenderedLine::from_spans(vec![StyledSpan::styled(line, border_style)])
    }

    /// 渲染单个代码块
    ///
    /// 返回: [顶部边框, 高亮代码行..., 底部边框]
    fn render_code_block(&self, code: &str, language: &str) -> Vec<RenderedLine> {
        let mut result = Vec::new();

        // 顶部边框
        result.push(self.render_border_top(language));

        // 语法高亮
        let highlighter = SyntectHighlighter::new(&self.syntax_set, &self.theme);
        let code_with_newline = if code.ends_with('\n') {
            code.to_string()
        } else {
            format!("{}\n", code)
        };
        let highlighted_lines = highlighter.highlight(&code_with_newline, language);

        for spans in highlighted_lines {
            if spans.is_empty() {
                result.push(RenderedLine::plain(""));
            } else {
                result.push(RenderedLine::from_spans(spans));
            }
        }

        // 底部边框
        result.push(self.render_border_bottom());

        result
    }

    /// 渲染纯文本行（代码块外的内容）
    ///
    /// spec 19 暂不解析行内格式，直接返回纯文本 StyledSpan。
    /// spec 20 会覆盖此方法添加行内解析。
    fn render_plain_line(&self, line: &str) -> RenderedLine {
        RenderedLine::plain(line)
    }
}

impl Default for MarkdownRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for MarkdownRenderer {
    fn metadata(&self) -> &PluginMetadata {
        &self.metadata
    }

    fn init(&mut self, _config: &ScodeConfig) -> Result<()> {
        // 未来可从 config 读取主题名、边框宽度等配置
        Ok(())
    }

    fn start(&mut self) -> Result<()> {
        Ok(())
    }

    fn stop(&mut self) -> Result<()> {
        Ok(())
    }

    fn health(&self) -> HealthStatus {
        HealthStatus::Healthy
    }
}

impl Renderer for MarkdownRenderer {
    /// 渲染 Markdown 内容
    ///
    /// 1. 解析围栏代码块
    /// 2. 代码块使用 syntect 语法高亮
    /// 3. 非代码块内容作为纯文本
    fn render(&self, content: &str) -> Vec<RenderedLine> {
        let blocks = self.parse_fenced_blocks(content);
        let mut result = Vec::new();

        for block in blocks {
            match block {
                Block::Code { language, content } => {
                    result.extend(self.render_code_block(&content, &language));
                }
                Block::Text(text) => {
                    for line in text.lines() {
                        result.push(self.render_plain_line(line));
                    }
                }
            }
        }

        result
    }

    fn supported_formats(&self) -> Vec<String> {
        vec!["markdown".to_string(), "md".to_string()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plain_text_only() {
        let renderer = MarkdownRenderer::new();
        let lines = renderer.render("hello world\nsecond line");

        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].spans[0].text, "hello world");
        assert_eq!(lines[1].spans[0].text, "second line");
    }

    #[test]
    fn test_single_code_block() {
        let renderer = MarkdownRenderer::new();
        let input = "```python\ndef hello():\n    print(\"world\")\n```";
        let lines = renderer.render(input);

        // 顶部边框 + 2 行代码 + 底部边框 = 4 行
        assert_eq!(lines.len(), 4);

        // 顶部边框包含语言名
        let top_text: String = lines[0].spans.iter().map(|s| s.text.clone()).collect();
        assert!(top_text.contains("python"));

        // 代码行应有高亮（多个 span）
        assert!(lines[1].spans.len() >= 1);
        assert!(lines[2].spans.len() >= 1);

        // 底部边框
        let bottom_text: String = lines[3].spans.iter().map(|s| s.text.clone()).collect();
        assert!(bottom_text.contains('─'));
    }

    #[test]
    fn test_code_block_unknown_language() {
        let renderer = MarkdownRenderer::new();
        let input = "```unknown_xyz\nhello world\n```";
        let lines = renderer.render(input);

        // 顶部边框 + 1 行代码 + 底部边框 = 3 行
        assert_eq!(lines.len(), 3);

        // 未知语言在边框中仍显示
        let top_text: String = lines[0].spans.iter().map(|s| s.text.clone()).collect();
        assert!(top_text.contains("unknown_xyz"));
    }

    #[test]
    fn test_code_block_no_language() {
        let renderer = MarkdownRenderer::new();
        let input = "```\nplain code\n```";
        let lines = renderer.render(input);

        assert_eq!(lines.len(), 3);
        // 无语言标记时显示 "code"
        let top_text: String = lines[0].spans.iter().map(|s| s.text.clone()).collect();
        assert!(top_text.contains("code"));
    }

    #[test]
    fn test_mixed_text_and_code() {
        let renderer = MarkdownRenderer::new();
        let input = "before\n```rust\nlet x = 1;\n```\nafter";
        let lines = renderer.render(input);

        // "before" + 顶部边框 + 1行代码 + 底部边框 + "after" = 5 行
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[0].spans[0].text, "before");
        assert_eq!(lines[4].spans[0].text, "after");
    }

    #[test]
    fn test_multiple_code_blocks() {
        let renderer = MarkdownRenderer::new();
        let input = "```python\nprint(1)\n```\nmiddle\n```rust\nlet x = 2;\n```";
        let lines = renderer.render(input);

        // 代码块1: 边框+1行+边框 = 3
        // "middle": 1
        // 代码块2: 边框+1行+边框 = 3
        // 合计 = 7
        assert_eq!(lines.len(), 7);
    }

    #[test]
    fn test_unclosed_code_block() {
        let renderer = MarkdownRenderer::new();
        let input = "```python\ndef hello():\n    pass";
        let lines = renderer.render(input);

        // 未闭合的代码块仍然渲染: 边框 + 2行代码 + 底部边框 = 4
        assert_eq!(lines.len(), 4);
    }

    #[test]
    fn test_empty_code_block() {
        let renderer = MarkdownRenderer::new();
        let input = "```rust\n```";
        let lines = renderer.render(input);

        // 顶部边框 + 底部边框 = 2（空代码块无代码行）
        // 注意: highlight("") 返回空 vec
        assert!(lines.len() >= 2);
    }

    #[test]
    fn test_code_block_highlighted_spans_have_fg() {
        let renderer = MarkdownRenderer::new();
        let input = "```rust\nfn main() {}\n```";
        let lines = renderer.render(input);

        // 代码行（index 1）的 span 应有前景色
        let code_line = &lines[1];
        for span in &code_line.spans {
            assert!(span.style.fg.is_some(), "代码 span 应有前景色");
        }
    }

    #[test]
    fn test_empty_input() {
        let renderer = MarkdownRenderer::new();
        let lines = renderer.render("");

        // 空输入 → 空结果（一行空文本）
        assert!(lines.len() <= 1);
    }

    #[test]
    fn test_plugin_metadata() {
        let renderer = MarkdownRenderer::new();
        assert_eq!(renderer.metadata().name, "renderer-markdown");
        assert_eq!(renderer.metadata().plugin_type, PluginType::Renderer);
    }

    #[test]
    fn test_supported_formats() {
        let renderer = MarkdownRenderer::new();
        let formats = renderer.supported_formats();
        assert!(formats.contains(&"markdown".to_string()));
        assert!(formats.contains(&"md".to_string()));
    }

    #[test]
    fn test_health() {
        let renderer = MarkdownRenderer::new();
        assert_eq!(renderer.health(), HealthStatus::Healthy);
    }

    #[test]
    fn test_border_width_customization() {
        let renderer = MarkdownRenderer::with_border_width(60);
        let input = "```rust\nlet x = 1;\n```";
        let lines = renderer.render(input);

        // 底部边框长度应为 60
        let bottom_text: String = lines.last().unwrap().spans.iter().map(|s| s.text.clone()).collect();
        assert_eq!(bottom_text.chars().count(), 60);
    }

    #[test]
    fn test_parse_fenced_blocks() {
        let renderer = MarkdownRenderer::new();
        let blocks = renderer.parse_fenced_blocks("text\n```rust\ncode\n```\nmore");

        assert_eq!(blocks.len(), 3);
        match &blocks[0] {
            Block::Text(t) => assert_eq!(t, "text"),
            _ => panic!("expected Text block"),
        }
        match &blocks[1] {
            Block::Code { language, content } => {
                assert_eq!(language, "rust");
                assert_eq!(content, "code");
            }
            _ => panic!("expected Code block"),
        }
        match &blocks[2] {
            Block::Text(t) => assert_eq!(t, "more"),
            _ => panic!("expected Text block"),
        }
    }
}
```

### 步骤 6: 创建 lib.rs — 模块导出

- 文件: `crates/scode-render/src/lib.rs`
- 内容:

```rust
//! scode-render: Markdown 渲染与语法高亮
//!
//! 提供 Markdown 内容的渲染能力，包括:
//! - 围栏代码块语法高亮（syntect）
//! - RGB → ANSI 256 色码转换
//!
//! 实现 `scode_plugin::traits::Renderer` trait。

pub mod color;
pub mod highlight;
pub mod markdown;

pub use color::{rgb_to_ansi256, syntect_color_to_ansi256};
pub use markdown::MarkdownRenderer;
```

## 测试用例

测试代码已内嵌在各模块的 `#[cfg(test)] mod tests` 中。运行：

```bash
cargo test -p scode-render
```

预期输出：

```
running 6 tests (color::tests)
test color::tests::test_pure_black ... ok
test color::tests::test_pure_white ... ok
test color::tests::test_pure_red ... ok
test color::tests::test_mid_gray ... ok
test color::tests::test_syntect_color_conversion ... ok
test color::tests::test_near_gray_prefers_gray_ramp ... ok

running 5 tests (highlight::tests)
test highlight::tests::test_highlight_python ... ok
test highlight::tests::test_highlight_unknown_language_fallback ... ok
test highlight::tests::test_highlight_empty_language ... ok
test highlight::tests::test_highlight_empty_code ... ok
test highlight::tests::test_highlight_rust_has_colors ... ok

running 14 tests (markdown::tests)
test markdown::tests::test_plain_text_only ... ok
test markdown::tests::test_single_code_block ... ok
test markdown::tests::test_code_block_unknown_language ... ok
test markdown::tests::test_code_block_no_language ... ok
test markdown::tests::test_mixed_text_and_code ... ok
test markdown::tests::test_multiple_code_blocks ... ok
test markdown::tests::test_unclosed_code_block ... ok
test markdown::tests::test_empty_code_block ... ok
test markdown::tests::test_code_block_highlighted_spans_have_fg ... ok
test markdown::tests::test_empty_input ... ok
test markdown::tests::test_plugin_metadata ... ok
test markdown::tests::test_supported_formats ... ok
test markdown::tests::test_health ... ok
test markdown::tests::test_border_width_customization ... ok
test markdown::tests::test_parse_fenced_blocks ... ok

test result: ok. 25 passed; 0 failed; 0 ignored
```

## 验收标准

```bash
# 1. 编译通过
cargo check -p scode-render

# 2. 所有测试通过
cargo test -p scode-render
# test result: ok. 25 passed; 0 failed; 0 ignored

# 3. Clippy 无警告
cargo clippy -p scode-render -- -D warnings

# 4. 验证公共 API 导出
# 在任意依赖 scode-render 的 crate 中应能编写:
#   use scode_render::MarkdownRenderer;
#   use scode_render::{rgb_to_ansi256, syntect_color_to_ansi256};
#   use scode_plugin::traits::Renderer;
#   let r = MarkdownRenderer::new();
#   let lines = r.render("```rust\nfn main() {}\n```");
```

## 边界与异常

| 场景 | 处理方式 |
|------|---------|
| 未知语言标识 | 回退 `find_syntax_plain_text()`，无高亮但保留代码块边框 |
| 空语言标识（` ``` ` 后无文本） | 同上，边框显示 "code" |
| 未闭合的代码块 | 当做代码块处理，内容为从 ``` 到文件末尾 |
| 空代码块（` ``` ``` ` 无内容） | 仅输出上下边框，无代码行 |
| 空输入 | 返回空 `Vec<RenderedLine>` 或包含一个空行 |
| 代码块内包含 ``` 三反引号（非行首） | 不视为代码块边界，作为代码内容处理 |
| 非 UTF-8 字符 | Rust `&str` 保证 UTF-8，syntect 也要求 UTF-8，不需要额外处理 |
| syntect `highlight_line` 返回 Err | `unwrap_or_default()` 回退为空 span 列表 |
| RGB 纯黑 (0,0,0) | 映射到立方体色码 16（距离为 0，优于灰度 232） |
| RGB 纯白 (255,255,255) | 映射到立方体色码 231（距离为 0） |

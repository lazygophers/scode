# 20-Markdown-行内格式

## 元信息
- 依赖: [01-项目脚手架, 02-错误与日志, 06-插件trait, 19-Markdown-代码块高亮]
- 产出:
  - `Cargo.toml`（修改，workspace.dependencies 添加 pulldown-cmark）
  - `crates/scode-render/Cargo.toml`（修改，添加 pulldown-cmark 依赖）
  - `crates/scode-render/src/inline.rs`（新建）
  - `crates/scode-render/src/table.rs`（新建）
  - `crates/scode-render/src/markdown.rs`（修改，重构为 pulldown-cmark 驱动）
  - `crates/scode-render/src/lib.rs`（修改，导出新模块）
- 预计代码行数: ~700
- 验收命令: `cargo test -p scode-render`

## 目标
在 spec 19 基础上，使用 `pulldown-cmark` 解析 Markdown AST，为非代码块区域添加行内格式解析（粗体、斜体、行内代码、链接、标题、引用、列表、分隔线、表格），统一由 `MarkdownRenderer::render()` 作为入口分发。

## 约束
- MUST: 使用 `pulldown-cmark` crate 解析 Markdown AST（不手写解析器）
- MUST: `render()` 方法为唯一入口：先用 pulldown-cmark 解析 → 代码块走 syntect 高亮 → 其他走行内格式
- MUST: 表格处理列对齐（左对齐/右对齐/居中）
- MUST: 保持 spec 19 的 syntect 代码块高亮能力不变
- MUST: 所有行内格式映射到 spec 06 定义的 `TextStyle` 字段
- MUST NOT: 不修改 spec 06 的类型定义
- MUST NOT: 不引入本 spec 未列出的外部依赖
- 只修改/创建以下文件: `Cargo.toml`, `crates/scode-render/Cargo.toml`, `crates/scode-render/src/lib.rs`, `crates/scode-render/src/inline.rs`, `crates/scode-render/src/table.rs`, `crates/scode-render/src/markdown.rs`

## 前置知识

spec 19 产出了:
- `MarkdownRenderer` 结构体（含 `syntax_set`, `theme`, `metadata`, `border_width`）
- `SyntectHighlighter` 语法高亮封装
- `rgb_to_ansi256` / `syntect_color_to_ansi256` 颜色转换
- `render_code_block()`, `render_border_top()`, `render_border_bottom()` 方法

spec 06 的 `TextStyle` 字段:
```rust
pub struct TextStyle {
    pub fg: Option<u8>,         // ANSI 256 色码
    pub bg: Option<u8>,         // ANSI 256 色码
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
}
```

### Markdown 格式到 TextStyle 的映射表

| Markdown 语法 | 渲染效果 | TextStyle 映射 |
|--------------|---------|---------------|
| `**bold**` | 粗体 | `bold: true` |
| `*italic*` | 斜体 | `italic: true` |
| `` `code` `` | 行内代码 | `fg: Some(223)`, `bg: Some(236)` |
| `[text](url)` | 链接 | `fg: Some(75)`, `underline: true` |
| `# heading` | 标题(H1) | `bold: true`, `fg: Some(215)` |
| `## heading` | 标题(H2) | `bold: true`, `fg: Some(214)` |
| `### heading` | 标题(H3) | `bold: true`, `fg: Some(213)` |
| `#### heading` | 标题(H4+) | `bold: true`, `fg: Some(212)` |
| `> quote` | 引用 | `fg: Some(245)` + 左侧 `│ ` 装饰 |
| `- item` | 列表 | 左侧 `• ` 装饰 |
| `1. item` | 有序列表 | 左侧 `1. ` 装饰 |
| `---` | 分隔线 | 全宽 `─` 字符 |
| `~~strike~~` | 删除线 | `strikethrough: true` |
| `| a | b |` | 表格 | 对齐 + `│` 边框 |

### ANSI 256 色码常量

```rust
const COLOR_INLINE_CODE_FG: u8 = 223;   // 浅黄（行内代码文字）
const COLOR_INLINE_CODE_BG: u8 = 236;   // 暗灰（行内代码背景）
const COLOR_LINK_FG: u8 = 75;           // 蓝色（链接）
const COLOR_HEADING_H1: u8 = 215;       // 橙色（H1）
const COLOR_HEADING_H2: u8 = 214;       // 浅橙（H2）
const COLOR_HEADING_H3: u8 = 213;       // 粉色（H3）
const COLOR_HEADING_H4: u8 = 212;       // 浅粉（H4+）
const COLOR_QUOTE_FG: u8 = 245;         // 灰色（引用）
const COLOR_QUOTE_BAR: u8 = 244;        // 暗灰（引用侧边栏）
const COLOR_TABLE_BORDER: u8 = 244;     // 暗灰（表格边框）
const COLOR_HR: u8 = 244;              // 暗灰（分隔线）
```

## 文件清单

| 文件路径 | 操作 | 说明 |
|---------|------|------|
| `Cargo.toml` | 修改 | `[workspace.dependencies]` 添加 `pulldown-cmark` |
| `crates/scode-render/Cargo.toml` | 修改 | `[dependencies]` 添加 `pulldown-cmark` |
| `crates/scode-render/src/inline.rs` | 新建 | 行内格式解析（粗体、斜体、代码、链接、标题、引用、列表、分隔线、删除线） |
| `crates/scode-render/src/table.rs` | 新建 | 表格渲染（列对齐、边框） |
| `crates/scode-render/src/markdown.rs` | 修改 | 重构 `render()` 为 pulldown-cmark 驱动 |
| `crates/scode-render/src/lib.rs` | 修改 | 导出 `inline` 和 `table` 模块 |

## 数据结构

```rust
// crates/scode-render/src/table.rs

/// 表格列对齐方式
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnAlignment {
    Left,
    Center,
    Right,
    None,
}

/// 表格数据（解析后的中间表示）
#[derive(Debug, Clone)]
pub struct TableData {
    /// 列对齐方式
    pub alignments: Vec<ColumnAlignment>,
    /// 表头行的单元格内容（每个单元格是 Vec<StyledSpan>）
    pub header: Vec<Vec<StyledSpan>>,
    /// 数据行的单元格内容
    pub rows: Vec<Vec<Vec<StyledSpan>>>,
}
```

## 函数签名

```rust
// crates/scode-render/src/inline.rs

use scode_plugin::types::{StyledSpan, TextStyle};

/// 行内格式样式栈
///
/// 跟踪当前 pulldown-cmark 事件流中的样式状态。
/// 支持嵌套（如 `**bold *bold-italic***`）。
pub struct InlineStyleStack {
    bold: bool,
    italic: bool,
    strikethrough: bool,
    /// 当前是否在行内代码中
    code: bool,
    /// 当前链接 URL（None 表示不在链接中）
    link_url: Option<String>,
}

impl InlineStyleStack {
    pub fn new() -> Self;

    /// 根据当前栈状态生成 TextStyle
    pub fn current_style(&self) -> TextStyle;

    /// 进入粗体
    pub fn push_bold(&mut self);
    /// 退出粗体
    pub fn pop_bold(&mut self);

    /// 进入斜体
    pub fn push_italic(&mut self);
    /// 退出斜体
    pub fn pop_italic(&mut self);

    /// 进入删除线
    pub fn push_strikethrough(&mut self);
    /// 退出删除线
    pub fn pop_strikethrough(&mut self);

    /// 进入链接
    pub fn push_link(&mut self, url: String);
    /// 退出链接
    pub fn pop_link(&mut self);
}

/// 将行内 Markdown 文本解析为 StyledSpan 序列
///
/// 使用 pulldown-cmark 解析行内元素，通过 InlineStyleStack 跟踪嵌套样式。
pub fn render_inline(text: &str) -> Vec<StyledSpan>;

/// 生成标题行
///
/// - `level`: 标题级别 (1-6)
/// - `spans`: 标题内容的 StyledSpan（已包含行内格式）
/// 返回: 添加标题样式（bold + 颜色）后的 RenderedLine
pub fn render_heading(level: u32, spans: Vec<StyledSpan>) -> RenderedLine;

/// 生成引用行
///
/// 在 spans 前添加 `│ ` 装饰，并设置灰色前景。
pub fn render_blockquote_line(spans: Vec<StyledSpan>) -> RenderedLine;

/// 生成无序列表项行
///
/// 在 spans 前添加 `• ` 装饰（含缩进）。
/// - `indent_level`: 嵌套层级 (0-based)
pub fn render_unordered_list_item(spans: Vec<StyledSpan>, indent_level: usize) -> RenderedLine;

/// 生成有序列表项行
///
/// 在 spans 前添加 `N. ` 装饰（含缩进）。
/// - `number`: 序号
/// - `indent_level`: 嵌套层级 (0-based)
pub fn render_ordered_list_item(
    spans: Vec<StyledSpan>,
    number: u64,
    indent_level: usize,
) -> RenderedLine;

/// 生成分隔线
///
/// 返回指定宽度的 `─` 行。
pub fn render_hr(width: usize) -> RenderedLine;
```

```rust
// crates/scode-render/src/table.rs

use scode_plugin::types::{RenderedLine, StyledSpan};

impl TableData {
    /// 计算每列的最大显示宽度
    fn column_widths(&self) -> Vec<usize>;

    /// 对齐单元格文本
    ///
    /// 根据 ColumnAlignment 和列宽填充空格:
    /// - Left: 右填充
    /// - Right: 左填充
    /// - Center: 两侧填充
    /// - None: 默认左对齐
    fn align_cell(
        spans: &[StyledSpan],
        width: usize,
        alignment: ColumnAlignment,
    ) -> Vec<StyledSpan>;

    /// 渲染表格为 RenderedLine 序列
    ///
    /// 输出格式:
    /// ```text
    /// │ Header1 │ Header2 │
    /// ├─────────┼─────────┤
    /// │ Cell1   │ Cell2   │
    /// │ Cell3   │ Cell4   │
    /// ```
    pub fn render(&self) -> Vec<RenderedLine>;

    /// 渲染表格分隔行
    ///
    /// 格式: `├─────────┼─────────┤`
    fn render_separator(&self, widths: &[usize]) -> RenderedLine;

    /// 渲染单行数据
    ///
    /// 格式: `│ cell1 │ cell2 │`
    fn render_row(
        &self,
        cells: &[Vec<StyledSpan>],
        widths: &[usize],
    ) -> RenderedLine;
}
```

```rust
// crates/scode-render/src/markdown.rs (修改后)

impl MarkdownRenderer {
    // ── 新增方法 ──

    /// 使用 pulldown-cmark 解析并渲染 Markdown 内容
    ///
    /// 这是 spec 20 后的新入口逻辑:
    /// 1. 使用 pulldown-cmark 解析 Markdown 为事件流
    /// 2. 遍历事件:
    ///    - CodeBlock 事件 → 收集内容，使用 syntect 高亮（spec 19）
    ///    - Heading 事件 → 收集内容，应用标题样式
    ///    - BlockQuote 事件 → 收集内容，添加引用装饰
    ///    - List 事件 → 收集内容，添加列表装饰
    ///    - Rule 事件 → 输出分隔线
    ///    - Table 事件 → 收集行/列数据，调用 TableData::render()
    ///    - Paragraph/Text/Code/... → 行内格式解析
    fn render_with_pulldown(&self, content: &str) -> Vec<RenderedLine>;

    /// 收集行内事件为 StyledSpan 序列
    ///
    /// 从 pulldown-cmark 事件流中提取连续的行内事件
    /// （Text, Code, Strong, Emphasis, Strikethrough, Link），
    /// 使用 InlineStyleStack 跟踪嵌套样式。
    fn collect_inline_spans(
        &self,
        events: &mut impl Iterator<Item = pulldown_cmark::Event<'_>>,
        end_tag: pulldown_cmark::TagEnd,
    ) -> Vec<StyledSpan>;
}
```

## 实现步骤

### 步骤 1: workspace 根添加 pulldown-cmark 依赖

- 文件: `Cargo.toml`
- 操作: 在 `[workspace.dependencies]` 追加一行

```toml
pulldown-cmark = "0.12"
```

- 预期结果: `cargo metadata` 可正常解析

### 步骤 2: 修改 scode-render 的 Cargo.toml

- 文件: `crates/scode-render/Cargo.toml`
- 操作: 在 `[dependencies]` 追加一行

```toml
pulldown-cmark = { workspace = true }
```

- 预期结果: `cargo check -p scode-render` 通过

### 步骤 3: 创建 inline.rs — 行内格式解析

- 文件: `crates/scode-render/src/inline.rs`
- 内容:

```rust
//! Markdown 行内格式解析
//!
//! 将 pulldown-cmark 的行内事件转换为带样式的 StyledSpan 序列。

use scode_plugin::types::{RenderedLine, StyledSpan, TextStyle};

// ──────────────────────────────────────────
// 颜色常量
// ──────────────────────────────────────────

pub const COLOR_INLINE_CODE_FG: u8 = 223;
pub const COLOR_INLINE_CODE_BG: u8 = 236;
pub const COLOR_LINK_FG: u8 = 75;
pub const COLOR_HEADING_H1: u8 = 215;
pub const COLOR_HEADING_H2: u8 = 214;
pub const COLOR_HEADING_H3: u8 = 213;
pub const COLOR_HEADING_H4: u8 = 212;
pub const COLOR_QUOTE_FG: u8 = 245;
pub const COLOR_QUOTE_BAR: u8 = 244;
pub const COLOR_HR: u8 = 244;

// ──────────────────────────────────────────
// 行内样式栈
// ──────────────────────────────────────────

/// 行内格式样式栈
///
/// 跟踪当前 pulldown-cmark 事件流中的样式状态。
/// 支持嵌套（如 `**bold *bold-italic***`）。
pub struct InlineStyleStack {
    bold: bool,
    italic: bool,
    strikethrough: bool,
    code: bool,
    link_url: Option<String>,
}

impl InlineStyleStack {
    pub fn new() -> Self {
        Self {
            bold: false,
            italic: false,
            strikethrough: false,
            code: false,
            link_url: None,
        }
    }

    /// 根据当前栈状态生成 TextStyle
    pub fn current_style(&self) -> TextStyle {
        if self.code {
            return TextStyle {
                fg: Some(COLOR_INLINE_CODE_FG),
                bg: Some(COLOR_INLINE_CODE_BG),
                bold: self.bold,
                italic: false,
                underline: false,
                strikethrough: false,
            };
        }

        TextStyle {
            fg: if self.link_url.is_some() {
                Some(COLOR_LINK_FG)
            } else {
                None
            },
            bg: None,
            bold: self.bold,
            italic: self.italic,
            underline: self.link_url.is_some(),
            strikethrough: self.strikethrough,
        }
    }

    pub fn push_bold(&mut self) {
        self.bold = true;
    }
    pub fn pop_bold(&mut self) {
        self.bold = false;
    }

    pub fn push_italic(&mut self) {
        self.italic = true;
    }
    pub fn pop_italic(&mut self) {
        self.italic = false;
    }

    pub fn push_strikethrough(&mut self) {
        self.strikethrough = true;
    }
    pub fn pop_strikethrough(&mut self) {
        self.strikethrough = false;
    }

    pub fn push_link(&mut self, url: String) {
        self.link_url = Some(url);
    }
    pub fn pop_link(&mut self) {
        self.link_url = None;
    }

    pub fn push_code(&mut self) {
        self.code = true;
    }
    pub fn pop_code(&mut self) {
        self.code = false;
    }
}

impl Default for InlineStyleStack {
    fn default() -> Self {
        Self::new()
    }
}

// ──────────────────────────────────────────
// 行内渲染函数
// ──────────────────────────────────────────

/// 将行内 Markdown 文本解析为 StyledSpan 序列
///
/// 使用 pulldown-cmark 解析行内元素，通过 InlineStyleStack 跟踪嵌套样式。
pub fn render_inline(text: &str) -> Vec<StyledSpan> {
    use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

    let mut options = Options::empty();
    options.insert(Options::ENABLE_STRIKETHROUGH);

    let parser = Parser::new_ext(text, options);
    let mut stack = InlineStyleStack::new();
    let mut spans = Vec::new();

    for event in parser {
        match event {
            Event::Start(Tag::Strong) => stack.push_bold(),
            Event::End(TagEnd::Strong) => stack.pop_bold(),

            Event::Start(Tag::Emphasis) => stack.push_italic(),
            Event::End(TagEnd::Emphasis) => stack.pop_italic(),

            Event::Start(Tag::Strikethrough) => stack.push_strikethrough(),
            Event::End(TagEnd::Strikethrough) => stack.pop_strikethrough(),

            Event::Start(Tag::Link { dest_url, .. }) => {
                stack.push_link(dest_url.to_string());
            }
            Event::End(TagEnd::Link) => stack.pop_link(),

            Event::Text(text) => {
                let style = stack.current_style();
                spans.push(StyledSpan::styled(text.to_string(), style));
            }

            Event::Code(code) => {
                let style = TextStyle {
                    fg: Some(COLOR_INLINE_CODE_FG),
                    bg: Some(COLOR_INLINE_CODE_BG),
                    ..TextStyle::default()
                };
                spans.push(StyledSpan::styled(code.to_string(), style));
            }

            Event::SoftBreak | Event::HardBreak => {
                spans.push(StyledSpan::plain(" "));
            }

            _ => {}
        }
    }

    spans
}

// ──────────────────────────────────────────
// 块级渲染函数
// ──────────────────────────────────────────

/// 获取标题颜色
pub fn heading_color(level: u32) -> u8 {
    match level {
        1 => COLOR_HEADING_H1,
        2 => COLOR_HEADING_H2,
        3 => COLOR_HEADING_H3,
        _ => COLOR_HEADING_H4,
    }
}

/// 生成标题行
///
/// - `level`: 标题级别 (1-6)
/// - `spans`: 标题内容的 StyledSpan（已包含行内格式）
///
/// 返回: 在 spans 上叠加 bold + 标题颜色后的 RenderedLine
pub fn render_heading(level: u32, spans: Vec<StyledSpan>) -> RenderedLine {
    let color = heading_color(level);
    let prefix = "#".repeat(level as usize);
    let prefix_style = TextStyle {
        fg: Some(color),
        bold: true,
        ..TextStyle::default()
    };

    let mut result = vec![StyledSpan::styled(format!("{} ", prefix), prefix_style)];

    // 叠加标题样式到每个 span
    for mut span in spans {
        span.style.bold = true;
        if span.style.fg.is_none() {
            span.style.fg = Some(color);
        }
        result.push(span);
    }

    RenderedLine::from_spans(result)
}

/// 生成引用行
///
/// 在 spans 前添加 `│ ` 装饰，并设置灰色前景。
pub fn render_blockquote_line(spans: Vec<StyledSpan>) -> RenderedLine {
    let bar_style = TextStyle {
        fg: Some(COLOR_QUOTE_BAR),
        bold: true,
        ..TextStyle::default()
    };

    let mut result = vec![StyledSpan::styled("│ ".to_string(), bar_style)];

    for mut span in spans {
        if span.style.fg.is_none() {
            span.style.fg = Some(COLOR_QUOTE_FG);
        }
        result.push(span);
    }

    RenderedLine::from_spans(result)
}

/// 生成无序列表项行
///
/// 在 spans 前添加 `• ` 装饰（含缩进）。
/// - `indent_level`: 嵌套层级 (0-based)
pub fn render_unordered_list_item(spans: Vec<StyledSpan>, indent_level: usize) -> RenderedLine {
    let indent = "  ".repeat(indent_level);
    let mut result = vec![StyledSpan::plain(format!("{}• ", indent))];
    result.extend(spans);
    RenderedLine::from_spans(result)
}

/// 生成有序列表项行
///
/// 在 spans 前添加 `N. ` 装饰（含缩进）。
pub fn render_ordered_list_item(
    spans: Vec<StyledSpan>,
    number: u64,
    indent_level: usize,
) -> RenderedLine {
    let indent = "  ".repeat(indent_level);
    let mut result = vec![StyledSpan::plain(format!("{}{}. ", indent, number))];
    result.extend(spans);
    RenderedLine::from_spans(result)
}

/// 生成分隔线
///
/// 返回指定宽度的 `─` 行。
pub fn render_hr(width: usize) -> RenderedLine {
    let style = TextStyle {
        fg: Some(COLOR_HR),
        ..TextStyle::default()
    };
    RenderedLine::from_spans(vec![StyledSpan::styled(
        "─".repeat(width),
        style,
    )])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plain_text() {
        let spans = render_inline("hello world");
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].text, "hello world");
        assert_eq!(spans[0].style, TextStyle::default());
    }

    #[test]
    fn test_bold() {
        let spans = render_inline("**bold text**");
        assert!(!spans.is_empty());
        let bold_span = spans.iter().find(|s| s.text.contains("bold")).unwrap();
        assert!(bold_span.style.bold);
    }

    #[test]
    fn test_italic() {
        let spans = render_inline("*italic text*");
        assert!(!spans.is_empty());
        let italic_span = spans.iter().find(|s| s.text.contains("italic")).unwrap();
        assert!(italic_span.style.italic);
    }

    #[test]
    fn test_inline_code() {
        let spans = render_inline("use `foo` here");
        let code_span = spans.iter().find(|s| s.text == "foo").unwrap();
        assert_eq!(code_span.style.fg, Some(COLOR_INLINE_CODE_FG));
        assert_eq!(code_span.style.bg, Some(COLOR_INLINE_CODE_BG));
    }

    #[test]
    fn test_link() {
        let spans = render_inline("[click](https://example.com)");
        let link_span = spans.iter().find(|s| s.text.contains("click")).unwrap();
        assert_eq!(link_span.style.fg, Some(COLOR_LINK_FG));
        assert!(link_span.style.underline);
    }

    #[test]
    fn test_strikethrough() {
        let spans = render_inline("~~deleted~~");
        let strike_span = spans.iter().find(|s| s.text.contains("deleted")).unwrap();
        assert!(strike_span.style.strikethrough);
    }

    #[test]
    fn test_nested_bold_italic() {
        let spans = render_inline("***bold and italic***");
        assert!(!spans.is_empty());
        // 嵌套样式: bold + italic 同时为 true
        let nested_span = spans
            .iter()
            .find(|s| s.text.contains("bold"))
            .unwrap();
        assert!(nested_span.style.bold);
        assert!(nested_span.style.italic);
    }

    #[test]
    fn test_heading_h1() {
        let spans = vec![StyledSpan::plain("Title")];
        let line = render_heading(1, spans);
        // 第一个 span 是 "# " 前缀
        assert!(line.spans[0].text.starts_with('#'));
        assert!(line.spans[0].style.bold);
        assert_eq!(line.spans[0].style.fg, Some(COLOR_HEADING_H1));
    }

    #[test]
    fn test_heading_h3() {
        let spans = vec![StyledSpan::plain("Sub")];
        let line = render_heading(3, spans);
        assert!(line.spans[0].text.starts_with("###"));
        assert_eq!(line.spans[0].style.fg, Some(COLOR_HEADING_H3));
    }

    #[test]
    fn test_blockquote() {
        let spans = vec![StyledSpan::plain("quoted")];
        let line = render_blockquote_line(spans);
        assert_eq!(line.spans[0].text, "│ ");
        assert_eq!(line.spans[0].style.fg, Some(COLOR_QUOTE_BAR));
        assert_eq!(line.spans[1].style.fg, Some(COLOR_QUOTE_FG));
    }

    #[test]
    fn test_unordered_list() {
        let spans = vec![StyledSpan::plain("item")];
        let line = render_unordered_list_item(spans, 0);
        assert_eq!(line.spans[0].text, "• ");

        let line2 = render_unordered_list_item(vec![StyledSpan::plain("nested")], 1);
        assert_eq!(line2.spans[0].text, "  • ");
    }

    #[test]
    fn test_ordered_list() {
        let spans = vec![StyledSpan::plain("first")];
        let line = render_ordered_list_item(spans, 1, 0);
        assert_eq!(line.spans[0].text, "1. ");

        let line2 = render_ordered_list_item(vec![StyledSpan::plain("nested")], 2, 1);
        assert_eq!(line2.spans[0].text, "  2. ");
    }

    #[test]
    fn test_hr() {
        let line = render_hr(40);
        let text: String = line.spans.iter().map(|s| s.text.clone()).collect();
        assert_eq!(text.chars().count(), 40);
        assert_eq!(line.spans[0].style.fg, Some(COLOR_HR));
    }

    #[test]
    fn test_empty_inline() {
        let spans = render_inline("");
        assert!(spans.is_empty());
    }
}
```

### 步骤 4: 创建 table.rs — 表格渲染

- 文件: `crates/scode-render/src/table.rs`
- 内容:

```rust
//! Markdown 表格渲染
//!
//! 将 pulldown-cmark 解析出的表格数据渲染为对齐的 RenderedLine 序列。

use scode_plugin::types::{RenderedLine, StyledSpan, TextStyle};

use crate::inline::COLOR_TABLE_BORDER;

/// 表格列对齐方式
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnAlignment {
    Left,
    Center,
    Right,
    None,
}

impl From<pulldown_cmark::Alignment> for ColumnAlignment {
    fn from(a: pulldown_cmark::Alignment) -> Self {
        match a {
            pulldown_cmark::Alignment::Left => ColumnAlignment::Left,
            pulldown_cmark::Alignment::Center => ColumnAlignment::Center,
            pulldown_cmark::Alignment::Right => ColumnAlignment::Right,
            pulldown_cmark::Alignment::None => ColumnAlignment::None,
        }
    }
}

/// 表格数据（解析后的中间表示）
#[derive(Debug, Clone)]
pub struct TableData {
    /// 列对齐方式
    pub alignments: Vec<ColumnAlignment>,
    /// 表头行的单元格内容（每个单元格是 Vec<StyledSpan>）
    pub header: Vec<Vec<StyledSpan>>,
    /// 数据行的单元格内容
    pub rows: Vec<Vec<Vec<StyledSpan>>>,
}

impl TableData {
    /// 创建空表格
    pub fn new(alignments: Vec<ColumnAlignment>) -> Self {
        Self {
            alignments,
            header: Vec::new(),
            rows: Vec::new(),
        }
    }

    /// 计算每列的最大显示宽度
    ///
    /// 遍历表头和所有数据行，取每列文本长度的最大值。
    /// 最小宽度为 3（保证至少能显示 `---`）。
    fn column_widths(&self) -> Vec<usize> {
        let num_cols = self.alignments.len();
        let mut widths = vec![3usize; num_cols];

        // 表头宽度
        for (i, cell) in self.header.iter().enumerate() {
            if i < num_cols {
                let w = cell_text_width(cell);
                widths[i] = widths[i].max(w);
            }
        }

        // 数据行宽度
        for row in &self.rows {
            for (i, cell) in row.iter().enumerate() {
                if i < num_cols {
                    let w = cell_text_width(cell);
                    widths[i] = widths[i].max(w);
                }
            }
        }

        widths
    }

    /// 对齐单元格文本
    ///
    /// 根据 ColumnAlignment 和列宽填充空格:
    /// - Left / None: 右填充
    /// - Right: 左填充
    /// - Center: 两侧填充
    fn align_cell(
        spans: &[StyledSpan],
        width: usize,
        alignment: ColumnAlignment,
    ) -> Vec<StyledSpan> {
        let text_width = spans.iter().map(|s| s.text.len()).sum::<usize>();
        let padding = width.saturating_sub(text_width);

        match alignment {
            ColumnAlignment::Right => {
                let mut result = vec![StyledSpan::plain(" ".repeat(padding))];
                result.extend(spans.iter().cloned());
                result
            }
            ColumnAlignment::Center => {
                let left_pad = padding / 2;
                let right_pad = padding - left_pad;
                let mut result = vec![StyledSpan::plain(" ".repeat(left_pad))];
                result.extend(spans.iter().cloned());
                result.push(StyledSpan::plain(" ".repeat(right_pad)));
                result
            }
            ColumnAlignment::Left | ColumnAlignment::None => {
                let mut result: Vec<StyledSpan> = spans.to_vec();
                result.push(StyledSpan::plain(" ".repeat(padding)));
                result
            }
        }
    }

    /// 渲染表格为 RenderedLine 序列
    ///
    /// 输出格式:
    /// ```text
    /// │ Header1 │ Header2 │
    /// ├─────────┼─────────┤
    /// │ Cell1   │ Cell2   │
    /// │ Cell3   │ Cell4   │
    /// ```
    pub fn render(&self) -> Vec<RenderedLine> {
        let widths = self.column_widths();
        let mut result = Vec::new();

        // 表头行
        if !self.header.is_empty() {
            result.push(self.render_row(&self.header, &widths));
            result.push(self.render_separator(&widths));
        }

        // 数据行
        for row in &self.rows {
            result.push(self.render_row(row, &widths));
        }

        result
    }

    /// 渲染表格分隔行
    ///
    /// 格式: `├─────────┼─────────┤`
    fn render_separator(&self, widths: &[usize]) -> RenderedLine {
        let border_style = TextStyle {
            fg: Some(COLOR_TABLE_BORDER),
            ..TextStyle::default()
        };

        let mut spans = vec![StyledSpan::styled("├".to_string(), border_style.clone())];

        for (i, &w) in widths.iter().enumerate() {
            // +2 for padding spaces around cell content
            spans.push(StyledSpan::styled(
                "─".repeat(w + 2),
                border_style.clone(),
            ));
            if i < widths.len() - 1 {
                spans.push(StyledSpan::styled("┼".to_string(), border_style.clone()));
            }
        }

        spans.push(StyledSpan::styled("┤".to_string(), border_style));

        RenderedLine::from_spans(spans)
    }

    /// 渲染单行数据
    ///
    /// 格式: `│ cell1 │ cell2 │`
    fn render_row(
        &self,
        cells: &[Vec<StyledSpan>],
        widths: &[usize],
    ) -> RenderedLine {
        let border_style = TextStyle {
            fg: Some(COLOR_TABLE_BORDER),
            ..TextStyle::default()
        };

        let mut spans = vec![StyledSpan::styled("│".to_string(), border_style.clone())];

        for (i, &w) in widths.iter().enumerate() {
            let alignment = self
                .alignments
                .get(i)
                .copied()
                .unwrap_or(ColumnAlignment::None);

            let cell = if i < cells.len() {
                &cells[i]
            } else {
                &vec![]
            };

            // 左空格
            spans.push(StyledSpan::plain(" ".to_string()));
            // 对齐内容
            spans.extend(Self::align_cell(cell, w, alignment));
            // 右空格
            spans.push(StyledSpan::plain(" ".to_string()));
            // 分隔符
            spans.push(StyledSpan::styled("│".to_string(), border_style.clone()));
        }

        RenderedLine::from_spans(spans)
    }
}

/// 计算单元格文本的显示宽度（所有 span 的 text 长度之和）
fn cell_text_width(spans: &[StyledSpan]) -> usize {
    spans.iter().map(|s| s.text.len()).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_table() {
        let mut table = TableData::new(vec![ColumnAlignment::Left, ColumnAlignment::Left]);
        table.header = vec![
            vec![StyledSpan::plain("Name")],
            vec![StyledSpan::plain("Value")],
        ];
        table.rows = vec![
            vec![
                vec![StyledSpan::plain("a")],
                vec![StyledSpan::plain("1")],
            ],
            vec![
                vec![StyledSpan::plain("bb")],
                vec![StyledSpan::plain("22")],
            ],
        ];

        let lines = table.render();
        // 表头 + 分隔线 + 2 数据行 = 4
        assert_eq!(lines.len(), 4);

        // 分隔线应包含 ├ 和 ┤
        let sep_text: String = lines[1].spans.iter().map(|s| s.text.clone()).collect();
        assert!(sep_text.contains('├'));
        assert!(sep_text.contains('┤'));
        assert!(sep_text.contains('┼'));
    }

    #[test]
    fn test_right_alignment() {
        let mut table = TableData::new(vec![ColumnAlignment::Right]);
        table.header = vec![vec![StyledSpan::plain("Num")]];
        table.rows = vec![
            vec![vec![StyledSpan::plain("1")]],
            vec![vec![StyledSpan::plain("123")]],
        ];

        let lines = table.render();
        // 数据行 "1" 应该被右对齐（前面有空格填充）
        let row0_text: String = lines[2].spans.iter().map(|s| s.text.clone()).collect();
        // "│  1 │" — 1 前面有额外空格
        assert!(row0_text.contains("  1"));
    }

    #[test]
    fn test_center_alignment() {
        let mut table = TableData::new(vec![ColumnAlignment::Center]);
        table.header = vec![vec![StyledSpan::plain("Title")]];
        table.rows = vec![vec![vec![StyledSpan::plain("a")]]];

        let lines = table.render();
        assert_eq!(lines.len(), 3);
    }

    #[test]
    fn test_empty_table() {
        let table = TableData::new(vec![ColumnAlignment::Left]);
        let lines = table.render();
        assert!(lines.is_empty());
    }

    #[test]
    fn test_table_with_missing_cells() {
        let mut table = TableData::new(vec![ColumnAlignment::Left, ColumnAlignment::Left]);
        table.header = vec![
            vec![StyledSpan::plain("A")],
            vec![StyledSpan::plain("B")],
        ];
        // 数据行只有一个单元格
        table.rows = vec![vec![vec![StyledSpan::plain("only-a")]]];

        let lines = table.render();
        // 不应 panic，缺失列显示为空
        assert_eq!(lines.len(), 3);
    }

    #[test]
    fn test_column_widths_minimum() {
        let table = TableData::new(vec![ColumnAlignment::Left]);
        let widths = table.column_widths();
        // 最小宽度为 3
        assert_eq!(widths[0], 3);
    }

    #[test]
    fn test_align_cell_left() {
        let spans = vec![StyledSpan::plain("hi")];
        let aligned = TableData::align_cell(&spans, 5, ColumnAlignment::Left);
        let text: String = aligned.iter().map(|s| s.text.clone()).collect();
        assert_eq!(text, "hi   ");
    }

    #[test]
    fn test_align_cell_right() {
        let spans = vec![StyledSpan::plain("hi")];
        let aligned = TableData::align_cell(&spans, 5, ColumnAlignment::Right);
        let text: String = aligned.iter().map(|s| s.text.clone()).collect();
        assert_eq!(text, "   hi");
    }

    #[test]
    fn test_align_cell_center() {
        let spans = vec![StyledSpan::plain("hi")];
        let aligned = TableData::align_cell(&spans, 6, ColumnAlignment::Center);
        let text: String = aligned.iter().map(|s| s.text.clone()).collect();
        assert_eq!(text, "  hi  ");
    }
}
```

### 步骤 5: 修改 markdown.rs — pulldown-cmark 驱动的渲染入口

- 文件: `crates/scode-render/src/markdown.rs`
- 操作: 重构 `render()` 方法，使用 pulldown-cmark 解析 Markdown AST，代码块走 syntect，其他走行内格式。保留 spec 19 的 `render_code_block`, `render_border_top`, `render_border_bottom` 方法不变。
- 内容（完整文件）:

```rust
//! Markdown 渲染器
//!
//! 使用 pulldown-cmark 解析 Markdown AST，代码块走 syntect 语法高亮，
//! 其他内容走行内格式解析。

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use syntect::highlighting::{Theme, ThemeSet};
use syntect::parsing::SyntaxSet;

use scode_config::ScodeConfig;
use scode_core::Result;
use scode_plugin::types::{
    HealthStatus, PluginMetadata, PluginType, RenderedLine, StyledSpan, TextStyle,
};
use scode_plugin::traits::{Plugin, Renderer};

use crate::highlight::SyntectHighlighter;
use crate::inline::{
    self, InlineStyleStack, COLOR_INLINE_CODE_FG, COLOR_INLINE_CODE_BG,
};
use crate::table::{ColumnAlignment, TableData};

/// 默认代码块边框宽度
const DEFAULT_BORDER_WIDTH: usize = 40;

/// 边框字符
const BORDER_CHAR: char = '─';

/// 代码块边框样式: 暗灰前景色 (ANSI 244)
const BORDER_FG: u8 = 244;

/// Markdown 渲染器
///
/// 使用 pulldown-cmark 解析 Markdown AST，代码块使用 syntect 语法高亮，
/// 其他内容使用行内格式解析。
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

    // ── 代码块渲染（来自 spec 19，保持不变） ──

    /// 生成代码块顶部边框行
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

        let prefix = format!("{}{} ", BORDER_CHAR, BORDER_CHAR);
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
    fn render_border_bottom(&self) -> RenderedLine {
        let border_style = TextStyle {
            fg: Some(BORDER_FG),
            ..TextStyle::default()
        };
        let line = BORDER_CHAR.to_string().repeat(self.border_width);
        RenderedLine::from_spans(vec![StyledSpan::styled(line, border_style)])
    }

    /// 渲染单个代码块
    fn render_code_block(&self, code: &str, language: &str) -> Vec<RenderedLine> {
        let mut result = Vec::new();
        result.push(self.render_border_top(language));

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

        result.push(self.render_border_bottom());
        result
    }

    // ── pulldown-cmark 驱动的渲染（spec 20 新增） ──

    /// 使用 pulldown-cmark 解析并渲染 Markdown 内容
    ///
    /// 遍历事件流:
    /// - CodeBlock → syntect 高亮
    /// - Heading → 标题样式
    /// - BlockQuote → 引用装饰
    /// - List → 列表装饰
    /// - Rule → 分隔线
    /// - Table → TableData::render()
    /// - Paragraph → 行内格式
    fn render_with_pulldown(&self, content: &str) -> Vec<RenderedLine> {
        let mut options = Options::empty();
        options.insert(Options::ENABLE_STRIKETHROUGH);
        options.insert(Options::ENABLE_TABLES);

        let parser = Parser::new_ext(content, options);
        let events: Vec<Event> = parser.collect();
        let mut iter = events.into_iter().peekable();
        let mut result = Vec::new();

        // 列表嵌套层级栈: Some(start_number) = 有序, None = 无序
        let mut list_stack: Vec<Option<u64>> = Vec::new();
        // 有序列表当前序号
        let mut list_counter: Vec<u64> = Vec::new();
        // 是否在引用块内
        let mut in_blockquote = false;
        // 表格状态
        let mut table_data: Option<TableData> = None;
        let mut in_table_head = false;
        let mut current_table_row: Vec<Vec<StyledSpan>> = Vec::new();
        let mut current_cell_spans: Vec<StyledSpan> = Vec::new();

        while let Some(event) = iter.next() {
            match event {
                // ── 代码块 ──
                Event::Start(Tag::CodeBlock(kind)) => {
                    let language = match &kind {
                        pulldown_cmark::CodeBlockKind::Fenced(lang) => lang.to_string(),
                        pulldown_cmark::CodeBlockKind::Indented => String::new(),
                    };
                    // 收集代码块内容
                    let mut code = String::new();
                    loop {
                        match iter.peek() {
                            Some(Event::End(TagEnd::CodeBlock)) => {
                                iter.next();
                                break;
                            }
                            Some(Event::Text(_)) => {
                                if let Some(Event::Text(text)) = iter.next() {
                                    code.push_str(&text);
                                }
                            }
                            None => break,
                            _ => {
                                iter.next();
                            }
                        }
                    }
                    result.extend(self.render_code_block(&code, &language));
                }

                // ── 标题 ──
                Event::Start(Tag::Heading { level, .. }) => {
                    let spans = self.collect_inline_events(&mut iter, TagEnd::Heading(level));
                    result.push(inline::render_heading(level as u32, spans));
                }

                // ── 引用块 ──
                Event::Start(Tag::BlockQuote(_)) => {
                    in_blockquote = true;
                }
                Event::End(TagEnd::BlockQuote(_)) => {
                    in_blockquote = false;
                }

                // ── 列表 ──
                Event::Start(Tag::List(start)) => {
                    list_stack.push(start);
                    list_counter.push(start.unwrap_or(1));
                }
                Event::End(TagEnd::List(_)) => {
                    list_stack.pop();
                    list_counter.pop();
                }

                // ── 列表项 ──
                Event::Start(Tag::Item) => {
                    let spans = self.collect_inline_events(&mut iter, TagEnd::Item);
                    let indent = list_stack.len().saturating_sub(1);

                    let line = if let Some(&Some(_)) = list_stack.last() {
                        // 有序列表
                        let counter_idx = list_counter.len() - 1;
                        let num = list_counter[counter_idx];
                        list_counter[counter_idx] = num + 1;
                        inline::render_ordered_list_item(spans, num, indent)
                    } else {
                        // 无序列表
                        inline::render_unordered_list_item(spans, indent)
                    };

                    if in_blockquote {
                        result.push(inline::render_blockquote_line(line.spans));
                    } else {
                        result.push(line);
                    }
                }

                // ── 段落 ──
                Event::Start(Tag::Paragraph) => {
                    let spans = self.collect_inline_events(&mut iter, TagEnd::Paragraph);
                    if in_blockquote {
                        result.push(inline::render_blockquote_line(spans));
                    } else {
                        result.push(RenderedLine::from_spans(spans));
                    }
                }

                // ── 分隔线 ──
                Event::Rule => {
                    result.push(inline::render_hr(self.border_width));
                }

                // ── 表格 ──
                Event::Start(Tag::Table(alignments)) => {
                    let col_aligns: Vec<ColumnAlignment> =
                        alignments.iter().map(|a| ColumnAlignment::from(*a)).collect();
                    table_data = Some(TableData::new(col_aligns));
                    in_table_head = false;
                }
                Event::End(TagEnd::Table) => {
                    if let Some(td) = table_data.take() {
                        result.extend(td.render());
                    }
                }
                Event::Start(Tag::TableHead) => {
                    in_table_head = true;
                    current_table_row.clear();
                }
                Event::End(TagEnd::TableHead) => {
                    if let Some(ref mut td) = table_data {
                        td.header = current_table_row.clone();
                    }
                    current_table_row.clear();
                    in_table_head = false;
                }
                Event::Start(Tag::TableRow) => {
                    current_table_row.clear();
                }
                Event::End(TagEnd::TableRow) => {
                    if let Some(ref mut td) = table_data {
                        td.rows.push(current_table_row.clone());
                    }
                    current_table_row.clear();
                }
                Event::Start(Tag::TableCell) => {
                    current_cell_spans.clear();
                }
                Event::End(TagEnd::TableCell) => {
                    current_table_row.push(current_cell_spans.clone());
                    current_cell_spans.clear();
                }

                // ── 表格内的行内内容 ──
                Event::Text(text) if table_data.is_some() => {
                    current_cell_spans.push(StyledSpan::plain(text.to_string()));
                }
                Event::Code(code) if table_data.is_some() => {
                    let style = TextStyle {
                        fg: Some(COLOR_INLINE_CODE_FG),
                        bg: Some(COLOR_INLINE_CODE_BG),
                        ..TextStyle::default()
                    };
                    current_cell_spans.push(StyledSpan::styled(code.to_string(), style));
                }

                // ── 其他事件忽略 ──
                _ => {}
            }
        }

        result
    }

    /// 收集行内事件为 StyledSpan 序列
    ///
    /// 从事件迭代器中提取连续的行内事件（Text, Code, Strong, Emphasis, 等），
    /// 直到遇到指定的 End 标签。使用 InlineStyleStack 跟踪嵌套样式。
    fn collect_inline_events(
        &self,
        iter: &mut impl Iterator<Item = Event<'_>>,
        end_tag: TagEnd,
    ) -> Vec<StyledSpan> {
        let mut stack = InlineStyleStack::new();
        let mut spans = Vec::new();

        for event in iter {
            match event {
                Event::End(ref tag) if *tag == end_tag => break,

                Event::Start(Tag::Strong) => stack.push_bold(),
                Event::End(TagEnd::Strong) => stack.pop_bold(),

                Event::Start(Tag::Emphasis) => stack.push_italic(),
                Event::End(TagEnd::Emphasis) => stack.pop_italic(),

                Event::Start(Tag::Strikethrough) => stack.push_strikethrough(),
                Event::End(TagEnd::Strikethrough) => stack.pop_strikethrough(),

                Event::Start(Tag::Link { dest_url, .. }) => {
                    stack.push_link(dest_url.to_string());
                }
                Event::End(TagEnd::Link) => stack.pop_link(),

                Event::Text(text) => {
                    let style = stack.current_style();
                    spans.push(StyledSpan::styled(text.to_string(), style));
                }

                Event::Code(code) => {
                    let style = TextStyle {
                        fg: Some(COLOR_INLINE_CODE_FG),
                        bg: Some(COLOR_INLINE_CODE_BG),
                        ..TextStyle::default()
                    };
                    spans.push(StyledSpan::styled(code.to_string(), style));
                }

                Event::SoftBreak | Event::HardBreak => {
                    spans.push(StyledSpan::plain(" "));
                }

                // 跳过嵌套的块级开始/结束标签（如列表项内的段落）
                Event::Start(Tag::Paragraph) | Event::End(TagEnd::Paragraph) => {}

                _ => {}
            }
        }

        spans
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
    /// 渲染 Markdown 内容（spec 20 入口）
    ///
    /// 使用 pulldown-cmark 解析 → 代码块走 syntect → 其他走行内格式
    fn render(&self, content: &str) -> Vec<RenderedLine> {
        self.render_with_pulldown(content)
    }

    fn supported_formats(&self) -> Vec<String> {
        vec!["markdown".to_string(), "md".to_string()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inline::{
        COLOR_HEADING_H1, COLOR_HEADING_H2, COLOR_HR, COLOR_INLINE_CODE_BG,
        COLOR_INLINE_CODE_FG, COLOR_LINK_FG, COLOR_QUOTE_BAR,
    };

    // ── 纯文本 ──

    #[test]
    fn test_plain_text() {
        let renderer = MarkdownRenderer::new();
        let lines = renderer.render("hello world");
        assert!(!lines.is_empty());
        let text: String = lines[0].spans.iter().map(|s| s.text.clone()).collect();
        assert!(text.contains("hello world"));
    }

    // ── 代码块（spec 19 回归） ──

    #[test]
    fn test_code_block_python() {
        let renderer = MarkdownRenderer::new();
        let input = "```python\ndef hello():\n    print(\"world\")\n```";
        let lines = renderer.render(input);

        // 至少有: 顶部边框 + 2行代码 + 底部边框
        assert!(lines.len() >= 4);

        // 顶部边框包含语言名
        let top_text: String = lines[0].spans.iter().map(|s| s.text.clone()).collect();
        assert!(top_text.contains("python"));
    }

    #[test]
    fn test_code_block_unknown_language() {
        let renderer = MarkdownRenderer::new();
        let input = "```nonexistent_xyz\nhello\n```";
        let lines = renderer.render(input);
        assert!(lines.len() >= 3);
    }

    #[test]
    fn test_code_block_no_language() {
        let renderer = MarkdownRenderer::new();
        let input = "```\nplain code\n```";
        let lines = renderer.render(input);
        assert!(lines.len() >= 3);
    }

    #[test]
    fn test_code_block_highlighted_spans_have_fg() {
        let renderer = MarkdownRenderer::new();
        let input = "```rust\nfn main() {}\n```";
        let lines = renderer.render(input);

        // 跳过边框行(0), 代码行(1) 的 span 应有前景色
        let code_line = &lines[1];
        for span in &code_line.spans {
            assert!(span.style.fg.is_some());
        }
    }

    // ── 行内格式 ──

    #[test]
    fn test_bold_text() {
        let renderer = MarkdownRenderer::new();
        let lines = renderer.render("**bold text**");
        assert!(!lines.is_empty());
        let bold_span = lines[0]
            .spans
            .iter()
            .find(|s| s.text.contains("bold"))
            .unwrap();
        assert!(bold_span.style.bold);
    }

    #[test]
    fn test_italic_text() {
        let renderer = MarkdownRenderer::new();
        let lines = renderer.render("*italic text*");
        assert!(!lines.is_empty());
        let italic_span = lines[0]
            .spans
            .iter()
            .find(|s| s.text.contains("italic"))
            .unwrap();
        assert!(italic_span.style.italic);
    }

    #[test]
    fn test_inline_code() {
        let renderer = MarkdownRenderer::new();
        let lines = renderer.render("use `foo` here");
        let code_span = lines[0]
            .spans
            .iter()
            .find(|s| s.text == "foo")
            .unwrap();
        assert_eq!(code_span.style.fg, Some(COLOR_INLINE_CODE_FG));
        assert_eq!(code_span.style.bg, Some(COLOR_INLINE_CODE_BG));
    }

    #[test]
    fn test_link() {
        let renderer = MarkdownRenderer::new();
        let lines = renderer.render("[click](https://example.com)");
        let link_span = lines[0]
            .spans
            .iter()
            .find(|s| s.text.contains("click"))
            .unwrap();
        assert_eq!(link_span.style.fg, Some(COLOR_LINK_FG));
        assert!(link_span.style.underline);
    }

    #[test]
    fn test_strikethrough() {
        let renderer = MarkdownRenderer::new();
        let lines = renderer.render("~~deleted~~");
        let strike_span = lines[0]
            .spans
            .iter()
            .find(|s| s.text.contains("deleted"))
            .unwrap();
        assert!(strike_span.style.strikethrough);
    }

    #[test]
    fn test_nested_bold_italic() {
        let renderer = MarkdownRenderer::new();
        let lines = renderer.render("***bold italic***");
        assert!(!lines.is_empty());
        let span = lines[0]
            .spans
            .iter()
            .find(|s| s.text.contains("bold"))
            .unwrap();
        assert!(span.style.bold);
        assert!(span.style.italic);
    }

    // ── 标题 ──

    #[test]
    fn test_heading_h1() {
        let renderer = MarkdownRenderer::new();
        let lines = renderer.render("# Title");
        assert!(!lines.is_empty());
        // 第一个 span 是 "# " 前缀
        assert!(lines[0].spans[0].text.starts_with('#'));
        assert!(lines[0].spans[0].style.bold);
        assert_eq!(lines[0].spans[0].style.fg, Some(COLOR_HEADING_H1));
    }

    #[test]
    fn test_heading_h2() {
        let renderer = MarkdownRenderer::new();
        let lines = renderer.render("## Subtitle");
        assert!(!lines.is_empty());
        assert_eq!(lines[0].spans[0].style.fg, Some(COLOR_HEADING_H2));
    }

    // ── 引用 ──

    #[test]
    fn test_blockquote() {
        let renderer = MarkdownRenderer::new();
        let lines = renderer.render("> quoted text");
        assert!(!lines.is_empty());
        // 第一个 span 是 "│ " 装饰
        assert_eq!(lines[0].spans[0].text, "│ ");
        assert_eq!(lines[0].spans[0].style.fg, Some(COLOR_QUOTE_BAR));
    }

    // ── 列表 ──

    #[test]
    fn test_unordered_list() {
        let renderer = MarkdownRenderer::new();
        let lines = renderer.render("- item 1\n- item 2");
        assert!(lines.len() >= 2);
        assert_eq!(lines[0].spans[0].text, "• ");
    }

    #[test]
    fn test_ordered_list() {
        let renderer = MarkdownRenderer::new();
        let lines = renderer.render("1. first\n2. second");
        assert!(lines.len() >= 2);
        assert_eq!(lines[0].spans[0].text, "1. ");
    }

    // ── 分隔线 ──

    #[test]
    fn test_hr() {
        let renderer = MarkdownRenderer::new();
        let lines = renderer.render("---");
        assert!(!lines.is_empty());
        let text: String = lines[0].spans.iter().map(|s| s.text.clone()).collect();
        assert!(text.contains('─'));
        assert_eq!(lines[0].spans[0].style.fg, Some(COLOR_HR));
    }

    // ── 表格 ──

    #[test]
    fn test_table_basic() {
        let renderer = MarkdownRenderer::new();
        let input = "| Name | Value |\n|------|-------|\n| a    | 1     |\n| b    | 2     |";
        let lines = renderer.render(input);

        // 表头 + 分隔线 + 2 数据行 = 4
        assert_eq!(lines.len(), 4);

        // 检查有表格边框字符
        let header_text: String = lines[0].spans.iter().map(|s| s.text.clone()).collect();
        assert!(header_text.contains('│'));
    }

    #[test]
    fn test_table_alignment() {
        let renderer = MarkdownRenderer::new();
        let input = "| Left | Center | Right |\n|:-----|:------:|------:|\n| a | b | c |";
        let lines = renderer.render(input);

        // 至少有 3 行（表头 + 分隔线 + 数据行）
        assert!(lines.len() >= 3);
    }

    // ── 混合内容 ──

    #[test]
    fn test_mixed_code_and_text() {
        let renderer = MarkdownRenderer::new();
        let input = "before\n\n```rust\nlet x = 1;\n```\n\nafter";
        let lines = renderer.render(input);

        // 应包含纯文本 + 代码块 + 纯文本
        let all_text: String = lines
            .iter()
            .flat_map(|l| l.spans.iter().map(|s| s.text.clone()))
            .collect();
        assert!(all_text.contains("before"));
        assert!(all_text.contains("after"));
    }

    #[test]
    fn test_mixed_heading_and_list() {
        let renderer = MarkdownRenderer::new();
        let input = "# Title\n\n- item 1\n- item 2\n\nParagraph.";
        let lines = renderer.render(input);
        assert!(lines.len() >= 4);
    }

    #[test]
    fn test_mixed_inline_formats() {
        let renderer = MarkdownRenderer::new();
        let input = "This has **bold** and *italic* and `code` text.";
        let lines = renderer.render(input);
        assert!(!lines.is_empty());

        // 应能找到不同样式的 span
        let has_bold = lines[0].spans.iter().any(|s| s.style.bold);
        let has_italic = lines[0].spans.iter().any(|s| s.style.italic);
        let has_code = lines[0]
            .spans
            .iter()
            .any(|s| s.style.fg == Some(COLOR_INLINE_CODE_FG));
        assert!(has_bold);
        assert!(has_italic);
        assert!(has_code);
    }

    // ── 空输入 ──

    #[test]
    fn test_empty_input() {
        let renderer = MarkdownRenderer::new();
        let lines = renderer.render("");
        assert!(lines.is_empty());
    }

    // ── 插件 trait ──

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
}
```

### 步骤 6: 修改 lib.rs — 导出新模块

- 文件: `crates/scode-render/src/lib.rs`
- 内容（完整替换）:

```rust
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
```

## 测试用例

测试代码已内嵌在各模块的 `#[cfg(test)] mod tests` 中。运行：

```bash
cargo test -p scode-render
```

预期输出：

```
running 6 tests (color::tests — 来自 spec 19，不变)
test color::tests::test_pure_black ... ok
test color::tests::test_pure_white ... ok
test color::tests::test_pure_red ... ok
test color::tests::test_mid_gray ... ok
test color::tests::test_syntect_color_conversion ... ok
test color::tests::test_near_gray_prefers_gray_ramp ... ok

running 5 tests (highlight::tests — 来自 spec 19，不变)
test highlight::tests::test_highlight_python ... ok
test highlight::tests::test_highlight_unknown_language_fallback ... ok
test highlight::tests::test_highlight_empty_language ... ok
test highlight::tests::test_highlight_empty_code ... ok
test highlight::tests::test_highlight_rust_has_colors ... ok

running 14 tests (inline::tests — spec 20 新增)
test inline::tests::test_plain_text ... ok
test inline::tests::test_bold ... ok
test inline::tests::test_italic ... ok
test inline::tests::test_inline_code ... ok
test inline::tests::test_link ... ok
test inline::tests::test_strikethrough ... ok
test inline::tests::test_nested_bold_italic ... ok
test inline::tests::test_heading_h1 ... ok
test inline::tests::test_heading_h3 ... ok
test inline::tests::test_blockquote ... ok
test inline::tests::test_unordered_list ... ok
test inline::tests::test_ordered_list ... ok
test inline::tests::test_hr ... ok
test inline::tests::test_empty_inline ... ok

running 9 tests (table::tests — spec 20 新增)
test table::tests::test_simple_table ... ok
test table::tests::test_right_alignment ... ok
test table::tests::test_center_alignment ... ok
test table::tests::test_empty_table ... ok
test table::tests::test_table_with_missing_cells ... ok
test table::tests::test_column_widths_minimum ... ok
test table::tests::test_align_cell_left ... ok
test table::tests::test_align_cell_right ... ok
test table::tests::test_align_cell_center ... ok

running 25 tests (markdown::tests — spec 19 回归 + spec 20 新增)
test markdown::tests::test_plain_text ... ok
test markdown::tests::test_code_block_python ... ok
test markdown::tests::test_code_block_unknown_language ... ok
test markdown::tests::test_code_block_no_language ... ok
test markdown::tests::test_code_block_highlighted_spans_have_fg ... ok
test markdown::tests::test_bold_text ... ok
test markdown::tests::test_italic_text ... ok
test markdown::tests::test_inline_code ... ok
test markdown::tests::test_link ... ok
test markdown::tests::test_strikethrough ... ok
test markdown::tests::test_nested_bold_italic ... ok
test markdown::tests::test_heading_h1 ... ok
test markdown::tests::test_heading_h2 ... ok
test markdown::tests::test_blockquote ... ok
test markdown::tests::test_unordered_list ... ok
test markdown::tests::test_ordered_list ... ok
test markdown::tests::test_hr ... ok
test markdown::tests::test_table_basic ... ok
test markdown::tests::test_table_alignment ... ok
test markdown::tests::test_mixed_code_and_text ... ok
test markdown::tests::test_mixed_heading_and_list ... ok
test markdown::tests::test_mixed_inline_formats ... ok
test markdown::tests::test_empty_input ... ok
test markdown::tests::test_plugin_metadata ... ok
test markdown::tests::test_supported_formats ... ok
test markdown::tests::test_health ... ok

test result: ok. 59 passed; 0 failed; 0 ignored
```

## 验收标准

```bash
# 1. 编译通过
cargo check -p scode-render

# 2. 所有测试通过（含 spec 19 回归测试）
cargo test -p scode-render
# test result: ok. 59 passed; 0 failed; 0 ignored

# 3. Clippy 无警告
cargo clippy -p scode-render -- -D warnings

# 4. 验证公共 API 导出
# 在任意依赖 scode-render 的 crate 中应能编写:
#   use scode_render::MarkdownRenderer;
#   use scode_render::inline::{render_inline, render_heading};
#   use scode_render::table::{TableData, ColumnAlignment};
#   use scode_plugin::traits::Renderer;
#   let r = MarkdownRenderer::new();
#   let lines = r.render("# Hello\n\n**bold** and *italic*\n\n```rust\nfn main(){}\n```");

# 5. spec 19 回归: 代码块高亮功能不受影响
#   let lines = r.render("```python\nprint(1)\n```");
#   // 仍然有 syntect 高亮和边框
```

## 边界与异常

| 场景 | 处理方式 |
|------|---------|
| 空输入 | `render()` 返回空 `Vec<RenderedLine>` |
| 仅空白行 | pulldown-cmark 解析为空段落或忽略，输出最多一个空行 |
| 嵌套格式 `***bold italic***` | InlineStyleStack 正确叠加 bold + italic |
| 超深嵌套列表 | indent_level 递增，显示宽度增加，无硬限制 |
| 表格列数不一致 | 缺失列显示为空，多余列被忽略（跟随 pulldown-cmark 行为） |
| 表格无表头 | `header` 为空时跳过表头和分隔线，直接渲染数据行 |
| 表格空单元格 | 显示为空白，宽度按最小值 3 处理 |
| 行内代码中包含特殊字符 | pulldown-cmark 正确解析，StyledSpan 保留原文 |
| 链接 URL 很长 | URL 不显示在输出中（仅显示链接文本），不影响宽度 |
| 分隔线 (`---`, `***`, `___`) | pulldown-cmark 统一解析为 `Rule` 事件 |
| 未闭合的行内格式 | pulldown-cmark 容错处理，作为普通文本输出 |
| Markdown 中 HTML 标签 | pulldown-cmark 生成 `Html` 事件，本实现忽略（不渲染 HTML） |
| 图片 `![alt](url)` | pulldown-cmark 生成 Image 事件，本实现忽略（TUI 不支持图片） |
| 代码块内的行内格式 | 不解析，全部交给 syntect 处理（正确行为） |

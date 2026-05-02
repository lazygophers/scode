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
pub const COLOR_TABLE_BORDER: u8 = 244;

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

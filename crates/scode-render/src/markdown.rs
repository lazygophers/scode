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
use crate::inline::{self, InlineStyleStack, COLOR_INLINE_CODE_FG, COLOR_INLINE_CODE_BG};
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
                }
                Event::End(TagEnd::Table) => {
                    if let Some(td) = table_data.take() {
                        result.extend(td.render());
                    }
                }
                Event::Start(Tag::TableHead) => {
                    current_table_row.clear();
                }
                Event::End(TagEnd::TableHead) => {
                    if let Some(ref mut td) = table_data {
                        td.header = current_table_row.clone();
                    }
                    current_table_row.clear();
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
    fn collect_inline_events<'a>(
        &self,
        iter: &mut impl Iterator<Item = Event<'a>>,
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

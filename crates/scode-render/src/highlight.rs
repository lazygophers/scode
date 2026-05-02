//! syntect 高亮引擎封装
//!
//! 对单个代码块执行语法高亮，输出 StyledSpan 行序列。

use syntect::easy::HighlightLines;
use syntect::highlighting::Theme;
use syntect::parsing::SyntaxSet;
use tracing::trace;

use crate::color::syntect_color_to_ansi256;
use scode_plugin::types::StyledSpan;

/// syntect 高亮引擎封装
pub struct SyntectHighlighter<'a> {
    syntax_set: &'a SyntaxSet,
    theme: &'a Theme,
}

impl<'a> SyntectHighlighter<'a> {
    /// 创建高亮器
    pub fn new(syntax_set: &'a SyntaxSet, theme: &'a Theme) -> Self {
        Self {
            syntax_set,
            theme,
        }
    }

    /// 对代码块内容执行语法高亮
    ///
    /// - `code`: 代码块内容（不含围栏标记）
    /// - `language`: 语言标识（如 "python"），为空或未知时回退纯文本
    /// - 返回: 每行一个 Vec<StyledSpan>
    pub fn highlight(&self, code: &str, language: &str) -> Vec<Vec<StyledSpan>> {
        // ── 选择语法 ──
        let syntax = if language.is_empty() {
            self.syntax_set.find_syntax_plain_text()
        } else {
            self.syntax_set
                .find_syntax_by_token(language)
                .unwrap_or_else(|| {
                    trace!("Unknown language '{}', falling back to plain text", language);
                    self.syntax_set.find_syntax_plain_text()
                })
        };

        // ── 创建逐行高亮器 ──
        let mut highlighter = HighlightLines::new(syntax, self.theme);

        // ── 逐行高亮 ──
        let mut lines = Vec::new();

        // 去除末尾的换行符，避免产生额外的空行
        let code = code.strip_suffix('\n').unwrap_or(code);

        for line in code.lines() {
            let spans = match highlighter.highlight_line(line, self.syntax_set) {
                Ok(highlighted) => {
                    highlighted
                        .into_iter()
                        .map(|(style, text)| StyledSpan {
                            text: text.to_string(),
                            style: scode_plugin::types::TextStyle {
                                fg: Some(syntect_color_to_ansi256(style.foreground)),
                                bg: None,
                                bold: false,
                                italic: false,
                                underline: false,
                                strikethrough: false,
                            },
                        })
                        .collect()
                }
                Err(_) => {
                    // 高亮失败，回退到纯文本
                    vec![StyledSpan {
                        text: line.to_string(),
                        style: scode_plugin::types::TextStyle::default(),
                    }]
                }
            };

            lines.push(spans);
        }

        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use syntect::highlighting::ThemeSet;

    #[test]
    fn test_highlight_python() {
        let syntax_set = SyntaxSet::load_defaults_newlines();
        let theme_set = ThemeSet::load_defaults();
        let theme = &theme_set.themes["base16-ocean.dark"];

        let highlighter = SyntectHighlighter::new(&syntax_set, theme);
        let code = "def hello():\n    print('world')\n";
        let result = highlighter.highlight(code, "python");

        assert_eq!(result.len(), 2); // 两行代码
        assert!(!result[0].is_empty()); // 第一行有内容
    }

    #[test]
    fn test_highlight_unknown_language_fallback() {
        let syntax_set = SyntaxSet::load_defaults_newlines();
        let theme_set = ThemeSet::load_defaults();
        let theme = &theme_set.themes["base16-ocean.dark"];

        let highlighter = SyntectHighlighter::new(&syntax_set, theme);
        let code = "unknown language code";
        let result = highlighter.highlight(code, "xyz-unknown-lang");

        // 应该回退到纯文本，但仍然返回一行
        assert_eq!(result.len(), 1);
    }

    #[test]
    fn test_highlight_empty_language() {
        let syntax_set = SyntaxSet::load_defaults_newlines();
        let theme_set = ThemeSet::load_defaults();
        let theme = &theme_set.themes["base16-ocean.dark"];

        let highlighter = SyntectHighlighter::new(&syntax_set, theme);
        let code = "code without language";
        let result = highlighter.highlight(code, "");

        // 空语言标识应回退到纯文本
        assert_eq!(result.len(), 1);
    }

    #[test]
    fn test_highlight_empty_code() {
        let syntax_set = SyntaxSet::load_defaults_newlines();
        let theme_set = ThemeSet::load_defaults();
        let theme = &theme_set.themes["base16-ocean.dark"];

        let highlighter = SyntectHighlighter::new(&syntax_set, theme);
        let result = highlighter.highlight("", "rust");

        // 空代码应返回空行
        assert_eq!(result.len(), 0);
    }

    #[test]
    fn test_highlight_rust_has_colors() {
        let syntax_set = SyntaxSet::load_defaults_newlines();
        let theme_set = ThemeSet::load_defaults();
        let theme = &theme_set.themes["base16-ocean.dark"];

        let highlighter = SyntectHighlighter::new(&syntax_set, theme);
        let code = "fn main() {}\n";
        let result = highlighter.highlight(code, "rust");

        assert_eq!(result.len(), 1);
        // 至少有一个 span 有前景色
        assert!(result[0].iter().any(|span| span.style.fg.is_some()));
    }
}

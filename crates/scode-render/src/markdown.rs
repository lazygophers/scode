//! Markdown 围栏代码块解析与渲染
//!
//! 解析 Markdown 围栏代码块并使用 syntect 进行语法高亮。
//! 代码块外的内容暂作纯文本传递（spec 20 扩展行内格式）。

use syntect::highlighting::ThemeSet;
use syntect::parsing::SyntaxSet;

use crate::highlight::SyntectHighlighter;
use scode_core::Result;
use scode_config::ScodeConfig;
use scode_plugin::traits::{Plugin, Renderer};
use scode_plugin::types::{HealthStatus, PluginMetadata, PluginType, RenderedLine, StyledSpan};

/// Markdown 渲染器
///
/// 解析 Markdown 围栏代码块并使用 syntect 进行语法高亮。
/// 代码块外的内容暂作纯文本传递（spec 20 扩展行内格式）。
#[derive(Debug)]
pub struct MarkdownRenderer {
    /// syntect 语法定义集
    syntax_set: SyntaxSet,
    /// syntect 高亮主题
    theme: ThemeSet,
    /// 插件元数据
    metadata: PluginMetadata,
    /// 代码块边框宽度（字符数）
    border_width: usize,
}

/// 解析过程中的块类型
enum Block {
    /// 代码块: (语言标识, 代码内容)
    Code { language: String, content: String },
    /// 普通文本行
    Text(String),
}

impl MarkdownRenderer {
    /// 创建 MarkdownRenderer
    ///
    /// 使用 syntect 内置的 `base16-ocean.dark` 主题和默认语法集。
    pub fn new() -> Self {
        Self {
            syntax_set: SyntaxSet::load_defaults_newlines(),
            theme: ThemeSet::load_defaults(),
            metadata: PluginMetadata {
                name: "markdown-renderer".to_string(),
                version: "0.1.0".to_string(),
                plugin_type: PluginType::Renderer,
                description: "Markdown renderer with syntax highlighting".to_string(),
                author: "scode".to_string(),
                dependencies: Vec::new(),
            },
            border_width: 40,
        }
    }

    /// 使用自定义边框宽度创建
    pub fn with_border_width(border_width: usize) -> Self {
        let mut renderer = Self::new();
        renderer.border_width = border_width;
        renderer
    }

    /// 解析围栏代码块
    ///
    /// 扫描输入文本，识别 ``` 开头/结尾行，提取语言标记和代码内容。
    fn parse_fenced_blocks(&self, content: &str) -> Vec<Block> {
        let mut blocks = Vec::new();
        let lines = content.lines().peekable();
        let mut in_code_block = false;
        let mut current_language = String::new();
        let mut current_content = String::new();

        for line in lines {
            if let Some(lang) = line.strip_prefix("```") {
                if !in_code_block {
                    // ── 代码块开始 ──
                    in_code_block = true;
                    current_language = lang.trim().to_string();
                    current_content.clear();
                } else {
                    // ── 代码块结束 ──
                    in_code_block = false;
                    blocks.push(Block::Code {
                        language: current_language.clone(),
                        content: current_content.clone(),
                    });
                    current_language.clear();
                    current_content.clear();
                }
            } else if in_code_block {
                current_content.push_str(line);
                current_content.push('\n');
            } else {
                blocks.push(Block::Text(line.to_string()));
            }
        }

        // 未闭合的代码块：当做代码块处理
        if in_code_block {
            blocks.push(Block::Code {
                language: current_language,
                content: current_content,
            });
        }

        blocks
    }

    /// 生成代码块顶部边框行
    ///
    /// 格式: `── python ──────────────`
    fn render_border_top(&self, language: &str) -> RenderedLine {
        let display_lang = if language.is_empty() { "code" } else { language };
        let prefix = format!("── {} ", display_lang);
        // 确保总长度至少为 border_width
        let suffix = if prefix.chars().count() < self.border_width {
            let remaining = self.border_width - prefix.chars().count();
            "─".repeat(remaining)
        } else {
            String::new()
        };

        RenderedLine {
            spans: vec![StyledSpan {
                text: format!("{}{}", prefix, suffix),
                style: scode_plugin::types::TextStyle {
                    fg: Some(242), // 灰色
                    bg: None,
                    bold: false,
                    italic: false,
                    underline: false,
                    strikethrough: false,
                },
            }],
        }
    }

    /// 生成代码块底部边框行
    ///
    /// 格式: `────────────────────────`
    fn render_border_bottom(&self) -> RenderedLine {
        RenderedLine {
            spans: vec![StyledSpan {
                text: "─".repeat(self.border_width),
                style: scode_plugin::types::TextStyle {
                    fg: Some(242),
                    bg: None,
                    bold: false,
                    italic: false,
                    underline: false,
                    strikethrough: false,
                },
            }],
        }
    }

    /// 渲染单个代码块
    ///
    /// 返回: [顶部边框, 高亮代码行..., 底部边框]
    fn render_code_block(&self, code: &str, language: &str) -> Vec<RenderedLine> {
        let mut lines = Vec::new();

        // 顶部边框
        lines.push(self.render_border_top(language));

        // 高亮代码行
        let theme = &self.theme.themes["base16-ocean.dark"];
        let highlighter = SyntectHighlighter::new(&self.syntax_set, theme);
        let highlighted = highlighter.highlight(code, language);

        for spans in highlighted {
            lines.push(RenderedLine { spans });
        }

        // 底部边框
        lines.push(self.render_border_bottom());

        lines
    }

    /// 渲染纯文本行（代码块外的内容）
    ///
    /// spec 19 暂不解析行内格式，直接返回纯文本 StyledSpan。
    /// spec 20 会覆盖此方法添加行内解析。
    fn render_plain_line(&self, line: &str) -> RenderedLine {
        RenderedLine {
            spans: vec![StyledSpan {
                text: line.to_string(),
                style: scode_plugin::types::TextStyle::default(),
            }],
        }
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
        // MarkdownRenderer 不需要初始化配置
        Ok(())
    }

    fn start(&mut self) -> Result<()> {
        // MarkdownRenderer 不需要启动资源
        Ok(())
    }

    fn stop(&mut self) -> Result<()> {
        // MarkdownRenderer 不需要释放资源
        Ok(())
    }

    fn health(&self) -> HealthStatus {
        HealthStatus::Healthy
    }
}

impl Renderer for MarkdownRenderer {
    fn render(&self, content: &str) -> Vec<RenderedLine> {
        let mut result = Vec::new();

        let blocks = self.parse_fenced_blocks(content);

        for block in blocks {
            match block {
                Block::Code { language, content } => {
                    result.extend(self.render_code_block(&content, &language));
                }
                Block::Text(line) => {
                    result.push(self.render_plain_line(&line));
                }
            }
        }

        result
    }

    fn supported_formats(&self) -> Vec<String> {
        vec!["markdown".to_string()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plain_text_only() {
        let renderer = MarkdownRenderer::new();
        let input = "Hello world\nThis is plain text";
        let result = renderer.render(input);

        // 两行纯文本
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].spans[0].text, "Hello world");
        assert_eq!(result[1].spans[0].text, "This is plain text");
    }

    #[test]
    fn test_single_code_block() {
        let renderer = MarkdownRenderer::new();
        let input = "```rust\nfn main() {}\n```";
        let result = renderer.render(input);

        // 顶部边框 + 1 行代码 + 底部边框
        assert!(result.len() >= 3);
        // 检查顶部边框包含语言名
        assert!(result[0].spans[0].text.contains("rust"));
    }

    #[test]
    fn test_code_block_unknown_language() {
        let renderer = MarkdownRenderer::new();
        let input = "```xyz-unknown\nsome code\n```";
        let result = renderer.render(input);

        // 应该仍然渲染，只是无高亮
        assert!(result.len() >= 3);
    }

    #[test]
    fn test_code_block_no_language() {
        let renderer = MarkdownRenderer::new();
        let input = "```\ncode\n```";
        let result = renderer.render(input);

        // 空语言标识应显示 "code"
        assert!(result[0].spans[0].text.contains("code"));
    }

    #[test]
    fn test_mixed_text_and_code() {
        let renderer = MarkdownRenderer::new();
        let input = "Before\n```rust\ncode\n```\nAfter";
        let result = renderer.render(input);

        // "Before" + 顶部边框 + "code" + 底部边框 + "After"
        assert!(result.len() >= 5);
        assert_eq!(result[0].spans[0].text, "Before");
        assert_eq!(result.last().unwrap().spans[0].text, "After");
    }

    #[test]
    fn test_multiple_code_blocks() {
        let renderer = MarkdownRenderer::new();
        let input = "```rust\nrust code\n```\n```python\npython code\n```";
        let result = renderer.render(input);

        // 两个代码块，每个都有上下边框
        assert!(result.len() >= 6);
    }

    #[test]
    fn test_unclosed_code_block() {
        let renderer = MarkdownRenderer::new();
        let input = "```rust\nunclosed code";
        let result = renderer.render(input);

        // 未闭合代码块应被处理
        assert!(result.len() >= 2);
    }

    #[test]
    fn test_empty_code_block() {
        let renderer = MarkdownRenderer::new();
        let input = "```rust\n```";
        let result = renderer.render(input);

        // 空代码块：只有上下边框，无代码行
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn test_code_block_highlighted_spans_have_fg() {
        let renderer = MarkdownRenderer::new();
        let input = "```rust\nfn main() {}\n```";
        let result = renderer.render(input);

        // 检查代码行（第2行，即索引1）有前景色
        if result.len() > 1 {
            assert!(result[1].spans.iter().any(|span| span.style.fg.is_some()));
        }
    }

    #[test]
    fn test_empty_input() {
        let renderer = MarkdownRenderer::new();
        let result = renderer.render("");

        // 空输入应返回空结果
        assert_eq!(result.len(), 0);
    }

    #[test]
    fn test_plugin_metadata() {
        let renderer = MarkdownRenderer::new();
        let meta = renderer.metadata();

        assert_eq!(meta.name, "markdown-renderer");
        assert_eq!(meta.plugin_type, PluginType::Renderer);
    }

    #[test]
    fn test_supported_formats() {
        let renderer = MarkdownRenderer::new();
        let formats = renderer.supported_formats();

        assert_eq!(formats, vec!["markdown"]);
    }

    #[test]
    fn test_health() {
        let renderer = MarkdownRenderer::new();
        let health = renderer.health();

        assert_eq!(health, HealthStatus::Healthy);
    }

    #[test]
    fn test_border_width_customization() {
        let renderer = MarkdownRenderer::with_border_width(20);
        let input = "```rust\ncode\n```";
        let result = renderer.render(input);

        // 顶部边框长度应为 20 个字符
        assert_eq!(result[0].spans[0].text.chars().count(), 20);
    }

    #[test]
    fn test_parse_fenced_blocks() {
        let renderer = MarkdownRenderer::new();
        let input = "text\n```rust\ncode\n```\nmore text";
        let blocks = renderer.parse_fenced_blocks(input);

        assert_eq!(blocks.len(), 3);
        match &blocks[0] {
            Block::Text(t) => assert_eq!(t, "text"),
            _ => panic!("Expected Text block"),
        }
        match &blocks[1] {
            Block::Code { language, content } => {
                assert_eq!(language, "rust");
                assert_eq!(content, "code\n");
            }
            _ => panic!("Expected Code block"),
        }
        match &blocks[2] {
            Block::Text(t) => assert_eq!(t, "more text"),
            _ => panic!("Expected Text block"),
        }
    }
}

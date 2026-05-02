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

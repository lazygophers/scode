// crates/scode-tui/src/input.rs

use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    text::Span,
    widgets::{Block, Borders, Paragraph, Widget, Wrap},
};
use unicode_width::UnicodeWidthStr;

// ──────────────────────────────────────────
// 常量
// ──────────────────────────────────────────

/// 输入历史最大条目数
const MAX_HISTORY: usize = 100;

/// 空输入时的占位符文本
const PLACEHOLDER: &str = "Type a message... (Enter to send, Shift+Enter for newline)";

// ──────────────────────────────────────────
// InputState
// ──────────────────────────────────────────

/// 输入区的数据状态
///
/// 管理文本编辑缓冲区、光标位置和输入历史。
/// cursor_pos 是 char 索引（非 byte），确保 Unicode 安全。
#[derive(Debug, Clone)]
pub struct InputState {
    /// 当前输入内容
    pub content: String,
    /// 光标位置（char 索引，0 = 最左侧）
    pub cursor_pos: usize,
    /// 输入历史（最新在末尾），最多 MAX_HISTORY 条
    pub history: Vec<String>,
    /// 当前浏览的历史索引（None = 未在浏览历史）
    ///
    /// Some(i) 表示正在查看 history[i]
    pub history_index: Option<usize>,
    /// 进入历史浏览时暂存的当前输入
    ///
    /// 从历史返回到最新位置时恢复此内容
    pub draft: String,
}

impl InputState {
    /// 创建空的输入状态
    pub fn new() -> Self {
        Self {
            content: String::new(),
            cursor_pos: 0,
            history: Vec::new(),
            history_index: None,
            draft: String::new(),
        }
    }

    /// 在光标位置插入一个字符，光标右移一位
    pub fn insert_char(&mut self, ch: char) {
        let mut chars: Vec<char> = self.content.chars().collect();
        chars.insert(self.cursor_pos, ch);
        self.content = chars.into_iter().collect();
        self.cursor_pos += 1;
    }

    /// 删除光标前一个字符（Backspace），光标左移一位
    ///
    /// 如果光标在位置 0，无操作。
    pub fn delete_char(&mut self) {
        if self.cursor_pos == 0 {
            return;
        }

        let mut chars: Vec<char> = self.content.chars().collect();
        chars.remove(self.cursor_pos - 1);
        self.content = chars.into_iter().collect();
        self.cursor_pos -= 1;
    }

    /// 光标左移一个字符
    ///
    /// 如果已在最左侧，无操作。
    pub fn move_left(&mut self) {
        if self.cursor_pos > 0 {
            self.cursor_pos -= 1;
        }
    }

    /// 光标右移一个字符
    ///
    /// 如果已在最右侧（content.chars().count()），无操作。
    pub fn move_right(&mut self) {
        if self.cursor_pos < self.char_count() {
            self.cursor_pos += 1;
        }
    }

    /// 光标移到行首（Home）
    pub fn move_home(&mut self) {
        self.cursor_pos = 0;
    }

    /// 光标移到行尾（End）
    pub fn move_end(&mut self) {
        self.cursor_pos = self.char_count();
    }

    /// 清除整行内容（Ctrl+U），光标回到位置 0
    pub fn clear_line(&mut self) {
        self.content.clear();
        self.cursor_pos = 0;
    }

    /// 删除光标前一个词（Ctrl+W）
    ///
    /// "词"的定义：从光标位置向左跳过空白，再跳过非空白字符。
    pub fn delete_word(&mut self) {
        if self.cursor_pos == 0 {
            return;
        }

        let chars: Vec<char> = self.content.chars().collect();
        let mut word_start = self.cursor_pos;

        // 向左跳过空白
        while word_start > 0 && chars[word_start - 1].is_whitespace() {
            word_start -= 1;
        }

        // 跳过非空白字符（即词本身）
        while word_start > 0 && !chars[word_start - 1].is_whitespace() {
            word_start -= 1;
        }

        // 删除 [word_start, cursor_pos) 范围的字符
        let start_byte = self.byte_offset(word_start);
        let end_byte = self.byte_offset(self.cursor_pos);
        self.content.drain(start_byte..end_byte);
        self.cursor_pos = word_start;
    }

    /// 插入换行符（Shift+Enter）
    pub fn newline(&mut self) {
        self.insert_char('\n');
    }

    /// 提交输入内容（Enter）
    ///
    /// 返回当前内容（trim 后），清空输入缓冲区，将内容加入历史。
    /// 如果内容为空或仅空白，不加入历史，返回空字符串。
    /// 同时重置 history_index 和 draft。
    pub fn submit(&mut self) -> String {
        let trimmed = self.content.trim().to_string();
        let result = if trimmed.is_empty() {
            String::new()
        } else {
            // 保存原始内容（未 trim）到历史
            self.add_to_history(self.content.clone());
            trimmed
        };

        // 清空状态
        self.content.clear();
        self.cursor_pos = 0;
        self.history_index = None;
        self.draft.clear();

        result
    }

    /// 将内容添加到历史记录
    ///
    /// 如果历史已满（MAX_HISTORY），移除最早的一条。
    /// 空字符串不加入历史。
    fn add_to_history(&mut self, content: String) {
        if content.trim().is_empty() {
            return;
        }
        if self.history.len() >= MAX_HISTORY {
            self.history.remove(0);
        }
        self.history.push(content);
    }

    /// 向上浏览历史（↑）
    ///
    /// 第一次按 ↑ 时，将当前内容存入 draft，显示最后一条历史。
    /// 继续按 ↑ 显示更早的历史。已到最早一条时无操作。
    pub fn history_up(&mut self) {
        if self.history.is_empty() {
            return;
        }

        match self.history_index {
            None => {
                // 第一次进入历史浏览：暂存当前输入
                self.draft = self.content.clone();
                let idx = self.history.len() - 1;
                self.history_index = Some(idx);
                self.content = self.history[idx].clone();
                self.cursor_pos = self.char_count();
            }
            Some(idx) => {
                if idx > 0 {
                    let new_idx = idx - 1;
                    self.history_index = Some(new_idx);
                    self.content = self.history[new_idx].clone();
                    self.cursor_pos = self.char_count();
                }
                // idx == 0 时无操作，已到最早历史
            }
        }
    }

    /// 向下浏览历史（↓）
    ///
    /// 向更新的历史移动。到达最新一条之后，恢复 draft 内容。
    /// 未在浏览历史时无操作。
    pub fn history_down(&mut self) {
        match self.history_index {
            None => {
                // 未在浏览历史，无操作
            }
            Some(idx) => {
                if idx + 1 < self.history.len() {
                    // 移动到更新的历史
                    let new_idx = idx + 1;
                    self.history_index = Some(new_idx);
                    self.content = self.history[new_idx].clone();
                    self.cursor_pos = self.char_count();
                } else {
                    // 超出最新历史，恢复 draft
                    self.history_index = None;
                    self.content = self.draft.clone();
                    self.draft.clear();
                    self.cursor_pos = self.char_count();
                }
            }
        }
    }

    /// 获取当前内容的字符数
    pub fn char_count(&self) -> usize {
        self.content.chars().count()
    }

    // ── 内部辅助 ──

    /// 将 char 索引转换为 byte 偏移
    ///
    /// char_idx 超出字符数时返回字符串末尾 byte 位置。
    fn byte_offset(&self, char_idx: usize) -> usize {
        self.content
            .char_indices()
            .nth(char_idx)
            .map(|(byte_pos, _)| byte_pos)
            .unwrap_or(self.content.len())
    }
}

impl Default for InputState {
    fn default() -> Self {
        Self::new()
    }
}

// ──────────────────────────────────────────
// InputWidget
// ──────────────────────────────────────────

/// 输入区 Widget
///
/// 渲染为 3 行高（含边框）的输入框。
/// 空内容时显示灰色占位符。
pub struct InputWidget<'a> {
    state: &'a InputState,
    /// 是否处于焦点状态（决定边框颜色）
    focused: bool,
}

impl<'a> InputWidget<'a> {
    /// 创建输入区 Widget
    pub fn new(state: &'a InputState, focused: bool) -> Self {
        Self { state, focused }
    }

    /// 计算光标在渲染区域中的 (x, y) 坐标（绝对坐标）
    ///
    /// 考虑左边框偏移（1 列）和 Unicode 字符宽度。
    /// 对于多行内容，计算换行后的行列位置。
    /// 返回 (column, row) 相对于 frame 原点。
    pub fn cursor_position(&self, area: Rect) -> (u16, u16) {
        // 边框内区域起始
        let inner_x = area.x + 1; // 左边框
        let inner_y = area.y + 1; // 上边框

        // 取光标前的文本
        let before_cursor: String = self
            .state
            .content
            .chars()
            .take(self.state.cursor_pos)
            .collect();

        // 按换行符分割，最后一段的列宽就是光标 x 偏移
        let lines: Vec<&str> = before_cursor.split('\n').collect();
        let row_offset = lines.len().saturating_sub(1) as u16;
        let last_line = lines.last().unwrap_or(&"");
        let col_offset = UnicodeWidthStr::width(*last_line) as u16;

        (inner_x + col_offset, inner_y + row_offset)
    }
}

impl<'a> Widget for InputWidget<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        // 边框样式
        let border_style = if self.focused {
            Style::default().fg(Color::Cyan)
        } else {
            Style::default().fg(Color::DarkGray)
        };

        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(border_style)
            .title(" Input ");

        if self.state.content.is_empty() {
            // 空内容：显示占位符
            let placeholder = Paragraph::new(Span::styled(
                PLACEHOLDER,
                Style::default().fg(Color::DarkGray),
            ))
            .block(block);
            placeholder.render(area, buf);
        } else {
            // 有内容：渲染输入文本
            let content = Paragraph::new(self.state.content.as_str())
                .block(block)
                .wrap(Wrap { trim: false });
            content.render(area, buf);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    // ── 基本创建测试 ──

    #[test]
    fn test_input_state_new() {
        let state = InputState::new();
        assert_eq!(state.content, "");
        assert_eq!(state.cursor_pos, 0);
        assert!(state.history.is_empty());
        assert_eq!(state.history_index, None);
        assert_eq!(state.draft, "");
    }

    #[test]
    fn test_input_state_default() {
        let state = InputState::default();
        assert_eq!(state.content, "");
        assert_eq!(state.cursor_pos, 0);
    }

    // ── insert_char 测试 ──

    #[test]
    fn test_insert_char_ascii() {
        let mut state = InputState::new();
        state.insert_char('h');
        state.insert_char('i');
        assert_eq!(state.content, "hi");
        assert_eq!(state.cursor_pos, 2);
    }

    #[test]
    fn test_insert_char_unicode() {
        let mut state = InputState::new();
        state.insert_char('你');
        state.insert_char('好');
        assert_eq!(state.content, "你好");
        assert_eq!(state.cursor_pos, 2);
        assert_eq!(state.char_count(), 2);
    }

    #[test]
    fn test_insert_char_middle() {
        let mut state = InputState::new();
        state.insert_char('a');
        state.insert_char('c');
        // 光标回到位置 1
        state.cursor_pos = 1;
        state.insert_char('b');
        assert_eq!(state.content, "abc");
        assert_eq!(state.cursor_pos, 2);
    }

    #[test]
    fn test_insert_char_emoji() {
        let mut state = InputState::new();
        state.insert_char('🎉');
        assert_eq!(state.content, "🎉");
        assert_eq!(state.cursor_pos, 1);
        assert_eq!(state.char_count(), 1);
    }

    // ── delete_char 测试 ──

    #[test]
    fn test_delete_char_basic() {
        let mut state = InputState::new();
        state.insert_char('a');
        state.insert_char('b');
        state.delete_char();
        assert_eq!(state.content, "a");
        assert_eq!(state.cursor_pos, 1);
    }

    #[test]
    fn test_delete_char_at_beginning() {
        let mut state = InputState::new();
        state.insert_char('a');
        state.cursor_pos = 0;
        state.delete_char(); // 无操作
        assert_eq!(state.content, "a");
        assert_eq!(state.cursor_pos, 0);
    }

    #[test]
    fn test_delete_char_empty() {
        let mut state = InputState::new();
        state.delete_char(); // 无操作，不 panic
        assert_eq!(state.content, "");
        assert_eq!(state.cursor_pos, 0);
    }

    #[test]
    fn test_delete_char_unicode() {
        let mut state = InputState::new();
        state.insert_char('你');
        state.insert_char('好');
        state.delete_char();
        assert_eq!(state.content, "你");
        assert_eq!(state.cursor_pos, 1);
    }

    // ── 光标移动测试 ──

    #[test]
    fn test_move_left() {
        let mut state = InputState::new();
        state.insert_char('a');
        state.insert_char('b');
        state.move_left();
        assert_eq!(state.cursor_pos, 1);
    }

    #[test]
    fn test_move_left_at_zero() {
        let mut state = InputState::new();
        state.move_left(); // 无操作
        assert_eq!(state.cursor_pos, 0);
    }

    #[test]
    fn test_move_right() {
        let mut state = InputState::new();
        state.insert_char('a');
        state.insert_char('b');
        state.cursor_pos = 0;
        state.move_right();
        assert_eq!(state.cursor_pos, 1);
    }

    #[test]
    fn test_move_right_at_end() {
        let mut state = InputState::new();
        state.insert_char('a');
        state.move_right(); // 已在末尾，无操作
        assert_eq!(state.cursor_pos, 1);
    }

    #[test]
    fn test_move_home() {
        let mut state = InputState::new();
        state.insert_char('a');
        state.insert_char('b');
        state.insert_char('c');
        state.move_home();
        assert_eq!(state.cursor_pos, 0);
    }

    #[test]
    fn test_move_end() {
        let mut state = InputState::new();
        state.insert_char('a');
        state.insert_char('b');
        state.cursor_pos = 0;
        state.move_end();
        assert_eq!(state.cursor_pos, 2);
    }

    // ── clear_line 测试 ──

    #[test]
    fn test_clear_line() {
        let mut state = InputState::new();
        state.insert_char('h');
        state.insert_char('i');
        state.clear_line();
        assert_eq!(state.content, "");
        assert_eq!(state.cursor_pos, 0);
    }

    #[test]
    fn test_clear_line_empty() {
        let mut state = InputState::new();
        state.clear_line(); // 无操作，不 panic
        assert_eq!(state.content, "");
        assert_eq!(state.cursor_pos, 0);
    }

    // ── delete_word 测试 ──

    #[test]
    fn test_delete_word_single_word() {
        let mut state = InputState::new();
        state.content = "hello world".to_string();
        state.cursor_pos = 11; // 末尾
        state.delete_word();
        assert_eq!(state.content, "hello ");
        assert_eq!(state.cursor_pos, 6);
    }

    #[test]
    fn test_delete_word_multiple_words() {
        let mut state = InputState::new();
        state.content = "one two three".to_string();
        state.cursor_pos = 13; // 末尾（"one two three" 有 13 个字符）
        state.delete_word();
        assert_eq!(state.content, "one two ");
        assert_eq!(state.cursor_pos, 8);
    }

    #[test]
    fn test_delete_word_trailing_spaces() {
        let mut state = InputState::new();
        state.content = "word   ".to_string();
        state.cursor_pos = 4; // "word" 之后，空格之前
        state.delete_word();
        assert_eq!(state.content, "   "); // 只删除词，空格保留
        assert_eq!(state.cursor_pos, 0);
    }

    #[test]
    fn test_delete_word_at_beginning() {
        let mut state = InputState::new();
        state.content = "word".to_string();
        state.cursor_pos = 0;
        state.delete_word(); // 无操作
        assert_eq!(state.content, "word");
        assert_eq!(state.cursor_pos, 0);
    }

    #[test]
    fn test_delete_word_chinese() {
        let mut state = InputState::new();
        state.content = "你好 世界".to_string(); // 添加空格作为词分隔
        state.cursor_pos = 5; // "世界" 之后
        state.delete_word();
        assert_eq!(state.content, "你好 "); // 只删除"世界"，保留空格
        assert_eq!(state.cursor_pos, 3);
    }

    // ── newline 测试 ──

    #[test]
    fn test_newline() {
        let mut state = InputState::new();
        state.newline();
        assert_eq!(state.content, "\n");
        assert_eq!(state.cursor_pos, 1);
    }

    // ── submit 测试 ──

    #[test]
    fn test_submit_basic() {
        let mut state = InputState::new();
        state.content = "hello".to_string();
        state.cursor_pos = 5;
        let result = state.submit();
        assert_eq!(result, "hello");
        assert_eq!(state.content, "");
        assert_eq!(state.cursor_pos, 0);
        assert_eq!(state.history.len(), 1);
        assert_eq!(state.history[0], "hello");
    }

    #[test]
    fn test_submit_empty() {
        let mut state = InputState::new();
        state.content = "".to_string();
        let result = state.submit();
        assert_eq!(result, "");
        assert_eq!(state.history.len(), 0); // 空内容不加入历史
    }

    #[test]
    fn test_submit_whitespace_only() {
        let mut state = InputState::new();
        state.content = "   ".to_string();
        let result = state.submit();
        assert_eq!(result, "");
        assert_eq!(state.history.len(), 0); // 仅空白不加入历史
    }

    #[test]
    fn test_submit_trims_whitespace() {
        let mut state = InputState::new();
        state.content = "  hello  ".to_string();
        let result = state.submit();
        assert_eq!(result, "hello"); // trim 后返回
        assert_eq!(state.history[0], "  hello  "); // 原始内容保存
    }

    #[test]
    fn test_submit_resets_history_browsing() {
        let mut state = InputState::new();
        state.content = "first".to_string();
        state.submit();
        state.content = "second".to_string();
        state.submit();

        // 用户开始输入但还没提交
        state.content = "draft".to_string();

        // 进入历史浏览，draft 被保存
        state.history_up();
        assert_eq!(state.content, "second");
        assert_eq!(state.history_index, Some(1));
        assert_eq!(state.draft, "draft");

        // 提交应重置历史浏览并清空 draft
        state.submit();
        assert_eq!(state.history_index, None);
        assert!(
            state.draft.is_empty(),
            "draft should be cleared after submit"
        );
    }

    // ── 历史浏览测试 ──

    #[test]
    fn test_history_up_empty_history() {
        let mut state = InputState::new();
        state.history_up(); // 无操作
        assert!(state.content.is_empty());
        assert_eq!(state.history_index, None);
        assert_eq!(state.draft, "");
    }

    #[test]
    fn test_history_up_single_entry() {
        let mut state = InputState::new();
        state.content = "test".to_string();
        state.submit();

        state.history_up();
        assert_eq!(state.content, "test");
        assert_eq!(state.history_index, Some(0));
        assert_eq!(state.draft, "");
    }

    #[test]
    fn test_history_up_multiple_entries() {
        let mut state = InputState::new();
        state.content = "first".to_string();
        state.submit();
        state.content = "second".to_string();
        state.submit();
        state.content = "third".to_string();
        state.submit();

        state.history_up(); // third
        assert_eq!(state.history_index, Some(2));
        state.history_up(); // second
        assert_eq!(state.history_index, Some(1));
        state.history_up(); // first
        assert_eq!(state.history_index, Some(0));
        state.history_up(); // 仍在 first，无操作
        assert_eq!(state.history_index, Some(0));
    }

    #[test]
    fn test_history_down_restores_draft() {
        let mut state = InputState::new();
        state.content = "first".to_string();
        state.submit();
        state.content = "second".to_string();
        state.submit();

        // 用户开始输入新内容但还没提交
        state.content = "draft".to_string();

        // 进入历史浏览
        state.history_up();
        assert_eq!(state.content, "second");
        assert_eq!(state.history_index, Some(1));
        assert_eq!(state.draft, "draft"); // draft 保存了用户的输入

        // 向下浏览，由于已经在最新历史，直接恢复 draft
        state.history_down();
        assert_eq!(state.content, "draft");
        assert_eq!(state.history_index, None);
    }

    #[test]
    fn test_history_down_no_history_browsing() {
        let mut state = InputState::new();
        state.history_down(); // 无操作
        assert!(state.content.is_empty());
        assert_eq!(state.history_index, None);
    }

    #[test]
    fn test_history_up_down_navigation() {
        let mut state = InputState::new();
        state.content = "first".to_string();
        state.submit();
        state.content = "second".to_string();
        state.submit();

        // 用户开始输入新内容
        state.content = "user input".to_string();

        // 浏览历史
        state.history_up();
        assert_eq!(state.content, "second");
        state.history_up();
        assert_eq!(state.content, "first");
        state.history_down();
        assert_eq!(state.content, "second");
        state.history_down();
        assert_eq!(state.content, "user input"); // 恢复 draft
        assert_eq!(state.history_index, None);
    }

    #[test]
    fn test_history_max_capacity() {
        let mut state = InputState::new();

        // 填满历史（101 条，会移除最早的）
        for i in 0..101 {
            state.content = format!("item{}", i);
            state.submit();
        }

        assert_eq!(state.history.len(), MAX_HISTORY);
        assert_eq!(state.history[0], "item1"); // item0 被移除
        assert_eq!(state.history.last(), Some(&"item100".to_string()));
    }

    // ── byte_offset 测试 ──

    #[test]
    fn test_byte_offset_ascii() {
        let mut state = InputState::new();
        state.content = "hello".to_string();
        assert_eq!(state.byte_offset(0), 0);
        assert_eq!(state.byte_offset(1), 1);
        assert_eq!(state.byte_offset(5), 5);
    }

    #[test]
    fn test_byte_offset_chinese() {
        let mut state = InputState::new();
        state.content = "你好".to_string();
        // "你" = 3 bytes (E4 BD A0 in UTF-8)
        assert_eq!(state.byte_offset(0), 0);
        assert_eq!(state.byte_offset(1), 3);
        assert_eq!(state.byte_offset(2), 6); // "好" = 3 bytes
    }

    // ── char_count 测试 ──

    #[test]
    fn test_char_count_empty() {
        let state = InputState::new();
        assert_eq!(state.char_count(), 0);
    }

    #[test]
    fn test_char_count_ascii() {
        let mut state = InputState::new();
        state.content = "hello".to_string();
        assert_eq!(state.char_count(), 5);
    }

    #[test]
    fn test_char_count_chinese() {
        let mut state = InputState::new();
        state.content = "你好".to_string();
        assert_eq!(state.char_count(), 2);
    }

    // ── InputWidget 渲染测试 ──

    #[test]
    fn test_widget_renders_without_panic() {
        let state = InputState::new();
        let widget = InputWidget::new(&state, true);

        let backend = TestBackend::new(80, 3);
        let mut terminal = Terminal::new(backend).unwrap();

        terminal
            .draw(|frame| {
                let area = frame.area();
                frame.render_widget(widget, area);
            })
            .unwrap();
    }

    #[test]
    fn test_widget_renders_with_content() {
        let mut state = InputState::new();
        state.insert_char('h');
        state.insert_char('i');
        let widget = InputWidget::new(&state, true);

        let backend = TestBackend::new(80, 3);
        let mut terminal = Terminal::new(backend).unwrap();

        terminal
            .draw(|frame| {
                let area = frame.area();
                frame.render_widget(widget, area);
            })
            .unwrap();
    }

    #[test]
    fn test_widget_unfocused_gray_border() {
        let state = InputState::new();
        let widget = InputWidget::new(&state, false);

        let backend = TestBackend::new(80, 3);
        let mut terminal = Terminal::new(backend).unwrap();

        terminal
            .draw(|frame| {
                let area = frame.area();
                frame.render_widget(widget, area);
            })
            .unwrap();
    }

    #[test]
    fn test_cursor_position_empty() {
        let state = InputState::new();
        let widget = InputWidget::new(&state, true);

        let backend = TestBackend::new(80, 3);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                let area = frame.area();
                let (x, y) = widget.cursor_position(area);
                widget.render(area, frame.buffer_mut());
                // 空内容，光标应在 (1, 1)（左边框 + 0 列）
                assert_eq!(x, 1);
                assert_eq!(y, 1);
            })
            .unwrap();
    }

    #[test]
    fn test_cursor_position_ascii() {
        let mut state = InputState::new();
        state.insert_char('a');
        state.insert_char('b');
        let widget = InputWidget::new(&state, true);

        let backend = TestBackend::new(80, 3);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                let area = frame.area();
                let (x, y) = widget.cursor_position(area);
                widget.render(area, frame.buffer_mut());
                // "ab" = 2 列宽
                assert_eq!(x, 3); // 左边框 + 2
                assert_eq!(y, 1);
            })
            .unwrap();
    }

    #[test]
    fn test_cursor_position_multiline() {
        let mut state = InputState::new();
        state.content = "ab\ncd".to_string();
        state.cursor_pos = 5; // 'd' 之后（末尾）
        let widget = InputWidget::new(&state, true);

        let backend = TestBackend::new(80, 3);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                let area = frame.area();
                let (x, y) = widget.cursor_position(area);
                widget.render(area, frame.buffer_mut());
                // 第二行 "cd" = 2 列宽
                assert_eq!(y, 2); // 第二行
                assert_eq!(x, 3); // 左边框 + 2
            })
            .unwrap();
    }
}

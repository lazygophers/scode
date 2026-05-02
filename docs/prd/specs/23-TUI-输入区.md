# 23-TUI-输入区

## 元信息
- 依赖: [01-项目脚手架, 02-错误与日志, 05-i18n框架, 08-消息总线, 21-TUI-布局框架]
- 产出:
  - `Cargo.toml`（修改，workspace.dependencies 添加 unicode-width）
  - `crates/scode-tui/Cargo.toml`（修改，添加 unicode-width 依赖）
  - `crates/scode-tui/src/input.rs`（新建）
  - `crates/scode-tui/src/app.rs`（修改，App 添加 InputState 字段）
  - `crates/scode-tui/src/layout.rs`（修改，输入区占位替换为 InputWidget）
  - `crates/scode-tui/src/lib.rs`（修改，导出 input 模块）
- 预计代码行数: ~520
- 验收命令: `cargo test -p scode-tui`

## 目标

实现 TUI 输入区组件：在终端底部 3 行（含边框）内提供文本编辑功能，支持多行输入（Shift+Enter）、输入历史浏览（上下箭头）、Unicode/中文安全的光标定位，以及空内容时的灰色占位符显示。

## 约束
- MUST: InputState 的 cursor_pos 是 char 索引（非 byte 索引），所有光标操作基于 char
- MUST: 中文字符占 2 列宽，使用 `unicode-width` crate 的 `UnicodeWidthStr` / `UnicodeWidthChar`
- MUST: 历史记录最多 100 条，超出时移除最早的
- MUST: 浏览历史时 draft 暂存当前输入，从历史返回时恢复 draft
- MUST: Enter 提交内容（返回内容字符串、清空输入、加入历史）
- MUST: Shift+Enter 插入换行符 `\n`
- MUST: 支持 Backspace（删除光标前字符）、Ctrl+U（清除整行）、Ctrl+W（删除光标前一个词）
- MUST: 支持 Home/End（光标到行首/行尾）、左右箭头移动
- MUST: 空内容时显示灰色占位符文本
- MUST: `InputWidget` impl `ratatui::widgets::Widget`
- MUST NOT: 引入本 spec 未列出的外部依赖（仅新增 unicode-width）
- 只修改以下文件: `Cargo.toml`, `crates/scode-tui/Cargo.toml`, `crates/scode-tui/src/input.rs`, `crates/scode-tui/src/app.rs`, `crates/scode-tui/src/layout.rs`, `crates/scode-tui/src/lib.rs`

## 前置知识

21-TUI-布局框架 产出了 `App`、输入区占位函数：

```rust
// crates/scode-tui/src/layout.rs
/// 输入区高度（行数，含边框）
const INPUT_AREA_HEIGHT: u16 = 3;

fn render_input_area(_app: &App) -> Paragraph<'static> {
    Paragraph::new("")
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(" Input "),
        )
}
```

22-TUI-状态栏 修改了 App，当前结构：

```rust
#[derive(Debug)]
pub struct App {
    pub mode: AppMode,
    pub running: bool,
    pub status_bar: StatusBarState,
}
```

## 文件清单

| 文件路径 | 操作 | 说明 |
|---------|------|------|
| `Cargo.toml` | 修改 | `[workspace.dependencies]` 添加 `unicode-width = "0.2"` |
| `crates/scode-tui/Cargo.toml` | 修改 | `[dependencies]` 添加 `unicode-width.workspace = true` |
| `crates/scode-tui/src/input.rs` | 新建 | InputState、InputWidget、所有编辑方法 |
| `crates/scode-tui/src/app.rs` | 修改 | App 添加 `pub input: InputState` 字段 |
| `crates/scode-tui/src/layout.rs` | 修改 | `render_input_area` 替换为使用 InputWidget |
| `crates/scode-tui/src/lib.rs` | 修改 | 添加 `pub mod input;` |

## 数据结构

```rust
// crates/scode-tui/src/input.rs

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
}

impl Default for InputState {
    fn default() -> Self {
        Self::new()
    }
}
```

## 函数签名

```rust
// crates/scode-tui/src/input.rs

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Widget},
};

// ──────────────────────────────────────────
// 编辑操作
// ──────────────────────────────────────────

impl InputState {
    /// 在光标位置插入一个字符，光标右移一位
    pub fn insert_char(&mut self, ch: char);

    /// 删除光标前一个字符（Backspace），光标左移一位
    ///
    /// 如果光标在位置 0，无操作。
    pub fn delete_char(&mut self);

    /// 光标左移一个字符
    ///
    /// 如果已在最左侧，无操作。
    pub fn move_left(&mut self);

    /// 光标右移一个字符
    ///
    /// 如果已在最右侧（content.chars().count()），无操作。
    pub fn move_right(&mut self);

    /// 光标移到行首（Home）
    pub fn move_home(&mut self);

    /// 光标移到行尾（End）
    pub fn move_end(&mut self);

    /// 清除整行内容（Ctrl+U），光标回到位置 0
    pub fn clear_line(&mut self);

    /// 删除光标前一个词（Ctrl+W）
    ///
    /// "词"的定义：从光标位置向左跳过空白，再跳过非空白字符。
    pub fn delete_word(&mut self);

    /// 插入换行符（Shift+Enter）
    pub fn newline(&mut self);

    /// 提交输入内容（Enter）
    ///
    /// 返回当前内容（trim 后），清空输入缓冲区，将内容加入历史。
    /// 如果内容为空或仅空白，不加入历史，返回空字符串。
    /// 同时重置 history_index 和 draft。
    pub fn submit(&mut self) -> String;

    /// 将内容添加到历史记录
    ///
    /// 如果历史已满（MAX_HISTORY），移除最早的一条。
    /// 空字符串不加入历史。
    fn add_to_history(&mut self, content: String);

    /// 向上浏览历史（↑）
    ///
    /// 第一次按 ↑ 时，将当前内容存入 draft，显示最后一条历史。
    /// 继续按 ↑ 显示更早的历史。已到最早一条时无操作。
    pub fn history_up(&mut self);

    /// 向下浏览历史（↓）
    ///
    /// 向更新的历史移动。到达最新一条之后，恢复 draft 内容。
    /// 未在浏览历史时无操作。
    pub fn history_down(&mut self);

    /// 获取当前内容的字符数
    pub fn char_count(&self) -> usize;
}

// ──────────────────────────────────────────
// InputWidget
// ──────────────────────────────────────────

/// 输入区 Widget
///
/// 渲染为 3 行高（含边框）的输入框。
/// 空内容时显示灰色占位符。
/// 光标位置通过 Frame::set_cursor_position 设置（调用方在 ui() 中处理）。
pub struct InputWidget<'a> {
    state: &'a InputState,
    /// 是否处于焦点状态（决定是否显示光标）
    focused: bool,
}

impl<'a> InputWidget<'a> {
    /// 创建输入区 Widget
    pub fn new(state: &'a InputState, focused: bool) -> Self;

    /// 计算光标在渲染区域中的 (x, y) 像素坐标
    ///
    /// 考虑边框偏移（左边框 1 列）和 Unicode 字符宽度。
    /// 返回 (column, row) 相对于 frame 原点。
    pub fn cursor_position(&self, area: Rect) -> (u16, u16);
}

impl<'a> Widget for InputWidget<'a> {
    fn render(self, area: Rect, buf: &mut Buffer);
}
```

## 实现步骤

### 步骤 1: 修改 workspace Cargo.toml 添加依赖

- 文件: `Cargo.toml`（workspace 根）
- 操作: 在 `[workspace.dependencies]` 中添加

```toml
unicode-width = "0.2"
```

### 步骤 2: 修改 crates/scode-tui/Cargo.toml

- 文件: `crates/scode-tui/Cargo.toml`
- 操作: 在 `[dependencies]` 中添加

```toml
unicode-width.workspace = true
```

### 步骤 3: 新建 input.rs

- 文件: `crates/scode-tui/src/input.rs`
- 操作: 新建

```rust
// crates/scode-tui/src/input.rs

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::Span,
    widgets::{Block, Borders, Paragraph, Widget, Wrap},
};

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
    pub history_index: Option<usize>,
    /// 进入历史浏览时暂存的当前输入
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

    // ── 编辑操作 ──

    /// 在光标位置插入一个字符，光标右移一位
    pub fn insert_char(&mut self, ch: char) {
        // 找到光标对应的 byte 位置
        let byte_pos = self.byte_offset(self.cursor_pos);
        self.content.insert(byte_pos, ch);
        self.cursor_pos += 1;
    }

    /// 删除光标前一个字符（Backspace），光标左移一位
    ///
    /// 如果光标在位置 0，无操作。
    pub fn delete_char(&mut self) {
        if self.cursor_pos == 0 {
            return;
        }
        self.cursor_pos -= 1;
        let byte_pos = self.byte_offset(self.cursor_pos);
        // 找到该 char 的 byte 长度并移除
        let ch = self.content[byte_pos..].chars().next().unwrap();
        self.content.drain(byte_pos..byte_pos + ch.len_utf8());
    }

    /// 光标左移一个字符
    pub fn move_left(&mut self) {
        if self.cursor_pos > 0 {
            self.cursor_pos -= 1;
        }
    }

    /// 光标右移一个字符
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
    /// "词"的定义：从光标位置向左先跳过空白字符，再跳过非空白字符。
    pub fn delete_word(&mut self) {
        if self.cursor_pos == 0 {
            return;
        }

        let chars: Vec<char> = self.content.chars().collect();
        let mut new_pos = self.cursor_pos;

        // 跳过光标前的空白
        while new_pos > 0 && chars[new_pos - 1].is_whitespace() {
            new_pos -= 1;
        }
        // 跳过非空白字符（即词本身）
        while new_pos > 0 && !chars[new_pos - 1].is_whitespace() {
            new_pos -= 1;
        }

        // 删除 [new_pos, cursor_pos) 范围的字符
        let start_byte = self.byte_offset(new_pos);
        let end_byte = self.byte_offset(self.cursor_pos);
        self.content.drain(start_byte..end_byte);
        self.cursor_pos = new_pos;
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
        for ch in "hello".chars() {
            state.insert_char(ch);
        }
        state.delete_word();
        assert_eq!(state.content, "");
        assert_eq!(state.cursor_pos, 0);
    }

    #[test]
    fn test_delete_word_multiple_words() {
        let mut state = InputState::new();
        for ch in "hello world".chars() {
            state.insert_char(ch);
        }
        state.delete_word();
        assert_eq!(state.content, "hello ");
        assert_eq!(state.cursor_pos, 6);
    }

    #[test]
    fn test_delete_word_trailing_spaces() {
        let mut state = InputState::new();
        for ch in "hello   ".chars() {
            state.insert_char(ch);
        }
        state.delete_word();
        // 先跳过空格，再跳过 "hello"
        assert_eq!(state.content, "");
        assert_eq!(state.cursor_pos, 0);
    }

    #[test]
    fn test_delete_word_at_beginning() {
        let mut state = InputState::new();
        state.insert_char('a');
        state.cursor_pos = 0;
        state.delete_word(); // 无操作
        assert_eq!(state.content, "a");
        assert_eq!(state.cursor_pos, 0);
    }

    #[test]
    fn test_delete_word_chinese() {
        let mut state = InputState::new();
        for ch in "你好 世界".chars() {
            state.insert_char(ch);
        }
        state.delete_word();
        assert_eq!(state.content, "你好 ");
        assert_eq!(state.cursor_pos, 3);
    }

    // ── newline 测试 ──

    #[test]
    fn test_newline() {
        let mut state = InputState::new();
        for ch in "line1".chars() {
            state.insert_char(ch);
        }
        state.newline();
        for ch in "line2".chars() {
            state.insert_char(ch);
        }
        assert_eq!(state.content, "line1\nline2");
        assert_eq!(state.cursor_pos, 11);
    }

    // ── submit 测试 ──

    #[test]
    fn test_submit_basic() {
        let mut state = InputState::new();
        for ch in "hello".chars() {
            state.insert_char(ch);
        }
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
        let result = state.submit();
        assert_eq!(result, "");
        assert!(state.history.is_empty());
    }

    #[test]
    fn test_submit_whitespace_only() {
        let mut state = InputState::new();
        for ch in "   ".chars() {
            state.insert_char(ch);
        }
        let result = state.submit();
        assert_eq!(result, "");
        assert!(state.history.is_empty());
    }

    #[test]
    fn test_submit_trims_whitespace() {
        let mut state = InputState::new();
        for ch in "  hello  ".chars() {
            state.insert_char(ch);
        }
        let result = state.submit();
        assert_eq!(result, "hello");
    }

    #[test]
    fn test_submit_resets_history_browsing() {
        let mut state = InputState::new();
        // 添加一条历史
        for ch in "first".chars() {
            state.insert_char(ch);
        }
        state.submit();

        // 开始浏览历史
        state.history_up();
        assert!(state.history_index.is_some());

        // 输入并提交
        state.clear_line();
        for ch in "second".chars() {
            state.insert_char(ch);
        }
        state.submit();

        // 确认浏览状态已重置
        assert_eq!(state.history_index, None);
        assert_eq!(state.draft, "");
    }

    // ── 历史浏览测试 ──

    #[test]
    fn test_history_up_empty_history() {
        let mut state = InputState::new();
        state.insert_char('x');
        state.history_up(); // 空历史，无操作
        assert_eq!(state.content, "x");
        assert_eq!(state.history_index, None);
    }

    #[test]
    fn test_history_up_single_entry() {
        let mut state = InputState::new();
        // 提交一条历史
        for ch in "first".chars() {
            state.insert_char(ch);
        }
        state.submit();

        // 输入 draft
        for ch in "current".chars() {
            state.insert_char(ch);
        }

        // 按 ↑
        state.history_up();
        assert_eq!(state.content, "first");
        assert_eq!(state.draft, "current");
        assert_eq!(state.history_index, Some(0));
    }

    #[test]
    fn test_history_up_multiple_entries() {
        let mut state = InputState::new();
        for msg in ["first", "second", "third"] {
            for ch in msg.chars() {
                state.insert_char(ch);
            }
            state.submit();
        }

        state.history_up(); // → "third"
        assert_eq!(state.content, "third");
        assert_eq!(state.history_index, Some(2));

        state.history_up(); // → "second"
        assert_eq!(state.content, "second");
        assert_eq!(state.history_index, Some(1));

        state.history_up(); // → "first"
        assert_eq!(state.content, "first");
        assert_eq!(state.history_index, Some(0));

        state.history_up(); // 已到最早，无操作
        assert_eq!(state.content, "first");
        assert_eq!(state.history_index, Some(0));
    }

    #[test]
    fn test_history_down_restores_draft() {
        let mut state = InputState::new();
        for ch in "history".chars() {
            state.insert_char(ch);
        }
        state.submit();

        // 输入 draft
        for ch in "my draft".chars() {
            state.insert_char(ch);
        }

        // 浏览历史再回来
        state.history_up();
        assert_eq!(state.content, "history");
        assert_eq!(state.draft, "my draft");

        state.history_down();
        assert_eq!(state.content, "my draft");
        assert_eq!(state.history_index, None);
        assert_eq!(state.draft, "");
    }

    #[test]
    fn test_history_down_no_history_browsing() {
        let mut state = InputState::new();
        state.insert_char('x');
        state.history_down(); // 未在浏览历史，无操作
        assert_eq!(state.content, "x");
    }

    #[test]
    fn test_history_up_down_navigation() {
        let mut state = InputState::new();
        for msg in ["aaa", "bbb", "ccc"] {
            for ch in msg.chars() {
                state.insert_char(ch);
            }
            state.submit();
        }

        for ch in "draft".chars() {
            state.insert_char(ch);
        }

        state.history_up();   // → "ccc"
        state.history_up();   // → "bbb"
        state.history_down(); // → "ccc"
        assert_eq!(state.content, "ccc");
        assert_eq!(state.history_index, Some(2));

        state.history_down(); // → restore draft
        assert_eq!(state.content, "draft");
        assert_eq!(state.history_index, None);
    }

    // ── 历史容量测试 ──

    #[test]
    fn test_history_max_capacity() {
        let mut state = InputState::new();
        for i in 0..110 {
            for ch in format!("msg{}", i).chars() {
                state.insert_char(ch);
            }
            state.submit();
        }
        // 应只保留最新 100 条
        assert_eq!(state.history.len(), MAX_HISTORY);
        // 最早的应该是 msg10（msg0~msg9 被移除）
        assert_eq!(state.history[0], "msg10");
        // 最新的应该是 msg109
        assert_eq!(state.history[99], "msg109");
    }

    // ── byte_offset 测试 ──

    #[test]
    fn test_byte_offset_ascii() {
        let mut state = InputState::new();
        for ch in "abc".chars() {
            state.insert_char(ch);
        }
        assert_eq!(state.byte_offset(0), 0);
        assert_eq!(state.byte_offset(1), 1);
        assert_eq!(state.byte_offset(2), 2);
        assert_eq!(state.byte_offset(3), 3); // 超出 → 字符串末尾
    }

    #[test]
    fn test_byte_offset_chinese() {
        let mut state = InputState::new();
        for ch in "你好".chars() {
            state.insert_char(ch);
        }
        // "你" 是 3 bytes UTF-8，"好" 是 3 bytes
        assert_eq!(state.byte_offset(0), 0);
        assert_eq!(state.byte_offset(1), 3);
        assert_eq!(state.byte_offset(2), 6);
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
        for ch in "hello".chars() {
            state.insert_char(ch);
        }
        assert_eq!(state.char_count(), 5);
    }

    #[test]
    fn test_char_count_chinese() {
        let mut state = InputState::new();
        for ch in "你好世界".chars() {
            state.insert_char(ch);
        }
        assert_eq!(state.char_count(), 4);
    }

    // ── cursor_position 测试 ──

    #[test]
    fn test_cursor_position_empty() {
        let state = InputState::new();
        let widget = InputWidget::new(&state, true);
        let area = Rect::new(0, 0, 80, 3);
        let (x, y) = widget.cursor_position(area);
        // 边框偏移: x=1, y=1
        assert_eq!(x, 1);
        assert_eq!(y, 1);
    }

    #[test]
    fn test_cursor_position_ascii() {
        let mut state = InputState::new();
        for ch in "hello".chars() {
            state.insert_char(ch);
        }
        let widget = InputWidget::new(&state, true);
        let area = Rect::new(0, 0, 80, 3);
        let (x, y) = widget.cursor_position(area);
        assert_eq!(x, 6); // 1(边框) + 5(字符)
        assert_eq!(y, 1);
    }

    #[test]
    fn test_cursor_position_chinese() {
        let mut state = InputState::new();
        for ch in "你好".chars() {
            state.insert_char(ch);
        }
        let widget = InputWidget::new(&state, true);
        let area = Rect::new(0, 0, 80, 3);
        let (x, y) = widget.cursor_position(area);
        // 中文每个字符占 2 列宽
        assert_eq!(x, 5); // 1(边框) + 4(2字符×2列)
        assert_eq!(y, 1);
    }

    #[test]
    fn test_cursor_position_after_newline() {
        let mut state = InputState::new();
        for ch in "line1".chars() {
            state.insert_char(ch);
        }
        state.newline();
        for ch in "ab".chars() {
            state.insert_char(ch);
        }
        let widget = InputWidget::new(&state, true);
        let area = Rect::new(0, 0, 80, 5);
        let (x, y) = widget.cursor_position(area);
        assert_eq!(x, 3); // 1(边框) + 2("ab")
        assert_eq!(y, 2); // 1(边框) + 1(第二行)
    }

    #[test]
    fn test_cursor_position_with_area_offset() {
        let state = InputState::new();
        let widget = InputWidget::new(&state, true);
        let area = Rect::new(10, 20, 80, 3);
        let (x, y) = widget.cursor_position(area);
        assert_eq!(x, 11); // 10 + 1(边框)
        assert_eq!(y, 21); // 20 + 1(边框)
    }

    // ── Widget 渲染测试 ──

    #[test]
    fn test_widget_renders_empty_with_placeholder() {
        let backend = TestBackend::new(80, 3);
        let mut terminal = Terminal::new(backend).unwrap();

        let state = InputState::new();

        terminal
            .draw(|frame| {
                let area = frame.area();
                let widget = InputWidget::new(&state, true);
                frame.render_widget(widget, area);
            })
            .unwrap();
    }

    #[test]
    fn test_widget_renders_with_content() {
        let backend = TestBackend::new(80, 3);
        let mut terminal = Terminal::new(backend).unwrap();

        let mut state = InputState::new();
        for ch in "hello world".chars() {
            state.insert_char(ch);
        }

        terminal
            .draw(|frame| {
                let area = frame.area();
                let widget = InputWidget::new(&state, true);
                frame.render_widget(widget, area);
            })
            .unwrap();
    }

    #[test]
    fn test_widget_renders_with_chinese() {
        let backend = TestBackend::new(80, 3);
        let mut terminal = Terminal::new(backend).unwrap();

        let mut state = InputState::new();
        for ch in "你好世界".chars() {
            state.insert_char(ch);
        }

        terminal
            .draw(|frame| {
                let area = frame.area();
                let widget = InputWidget::new(&state, true);
                frame.render_widget(widget, area);
            })
            .unwrap();
    }

    #[test]
    fn test_widget_unfocused_renders_without_panic() {
        let backend = TestBackend::new(80, 3);
        let mut terminal = Terminal::new(backend).unwrap();

        let state = InputState::new();

        terminal
            .draw(|frame| {
                let area = frame.area();
                let widget = InputWidget::new(&state, false);
                frame.render_widget(widget, area);
            })
            .unwrap();
    }
}
```

### 步骤 4: 修改 app.rs，添加 InputState 字段

- 文件: `crates/scode-tui/src/app.rs`
- 操作: 修改

在 `App` 结构体中添加 `input` 字段：

```rust
// crates/scode-tui/src/app.rs（修改部分）

use crate::input::InputState;
use crate::status_bar::StatusBarState;

#[derive(Debug)]
pub struct App {
    /// 当前模式
    pub mode: AppMode,
    /// 是否仍在运行（设为 false 退出事件循环）
    pub running: bool,
    /// 状态栏状态
    pub status_bar: StatusBarState,
    /// 输入区状态
    pub input: InputState,
}

impl App {
    pub fn new() -> Self {
        Self {
            mode: AppMode::Normal,
            running: true,
            status_bar: StatusBarState::new(),
            input: InputState::new(),
        }
    }

    // quit() 和 switch_mode() 保持不变
}
```

### 步骤 5: 修改 layout.rs，替换输入区占位

- 文件: `crates/scode-tui/src/layout.rs`
- 操作: 修改

将 `render_input_area` 替换为使用 `InputWidget`，并在 `ui()` 中设置光标位置：

```rust
// crates/scode-tui/src/layout.rs（修改部分）

use crate::input::InputWidget;

// 在 ui() 函数中，替换输入区渲染：
// 原来:
//   let input_area = render_input_area(app);
//   frame.render_widget(input_area, chunks[2]);
// 替换为:
    let input_widget = InputWidget::new(&app.input, app.mode == AppMode::Normal);
    let input_area = chunks[2];
    frame.render_widget(input_widget, input_area);

    // 在 Normal 模式下设置光标位置
    if app.mode == AppMode::Normal {
        let cursor_widget = InputWidget::new(&app.input, true);
        let (cx, cy) = cursor_widget.cursor_position(input_area);
        frame.set_cursor_position((cx, cy));
    }

// 删除旧的 render_input_area 函数
```

### 步骤 6: 修改 lib.rs，导出模块

- 文件: `crates/scode-tui/src/lib.rs`
- 操作: 修改

```rust
// crates/scode-tui/src/lib.rs（新增行）

pub mod input;
```

## 测试用例

| 测试函数 | 验证内容 |
|---------|---------|
| `test_input_state_new` | 默认值：空内容、cursor=0、空历史 |
| `test_insert_char_ascii` | ASCII 字符插入，cursor 递增 |
| `test_insert_char_unicode` | 中文字符插入，cursor 按 char 计数 |
| `test_insert_char_middle` | 在中间位置插入字符 |
| `test_insert_char_emoji` | Emoji 插入（4 bytes UTF-8）|
| `test_delete_char_basic` | 删除最后一个字符 |
| `test_delete_char_at_beginning` | 光标在 0 位置删除，无操作 |
| `test_delete_char_empty` | 空内容删除，不 panic |
| `test_delete_char_unicode` | 删除中文字符 |
| `test_move_left` / `test_move_right` | 基本光标移动 |
| `test_move_left_at_zero` | 左移到头，无操作 |
| `test_move_right_at_end` | 右移到尾，无操作 |
| `test_move_home` / `test_move_end` | Home/End |
| `test_clear_line` | Ctrl+U 清空 |
| `test_clear_line_empty` | 空内容清空，不 panic |
| `test_delete_word_*` | 单词删除各种场景 |
| `test_newline` | Shift+Enter 插入换行 |
| `test_submit_basic` | 提交并加入历史 |
| `test_submit_empty` | 空提交不加历史 |
| `test_submit_whitespace_only` | 纯空白提交不加历史 |
| `test_submit_trims_whitespace` | 返回值 trim |
| `test_submit_resets_history_browsing` | 提交重置历史浏览状态 |
| `test_history_up_empty_history` | 空历史按 ↑ 无操作 |
| `test_history_up_single_entry` | 单条历史浏览 |
| `test_history_up_multiple_entries` | 多条历史逐条浏览 |
| `test_history_down_restores_draft` | ↓ 恢复 draft |
| `test_history_down_no_history_browsing` | 未在浏览时 ↓ 无操作 |
| `test_history_up_down_navigation` | 上下交替导航 |
| `test_history_max_capacity` | 超出 100 条自动淘汰最早的 |
| `test_byte_offset_ascii` / `test_byte_offset_chinese` | char→byte 转换正确 |
| `test_char_count_*` | 字符计数（空/ASCII/中文）|
| `test_cursor_position_*` | 光标坐标计算（空/ASCII/中文/换行/偏移）|
| `test_widget_renders_*` | Widget 渲染不 panic（空/有内容/中文/失焦）|

## 验收标准
1. `cargo test -p scode-tui` 全部通过
2. `cargo clippy -p scode-tui -- -D warnings` 无警告
3. 中文字符插入/删除/光标移动均基于 char 索引，不会 panic
4. 历史浏览时 draft 正确暂存/恢复
5. 历史容量不超过 100 条
6. 空内容时显示占位符
7. 光标位置计算正确考虑 Unicode 宽度和边框偏移

## 边界与异常
- **空内容删除**: `delete_char()`、`delete_word()` 在空内容或 cursor=0 时无操作，不 panic
- **Unicode 边界**: 所有字符串操作通过 `byte_offset()` 转换 char→byte 索引，避免在 UTF-8 多字节序列中间切割
- **Emoji**: 4 字节 UTF-8 字符（如 🎉）被视为 1 个 char，可正常插入/删除
- **超长输入**: 不做主动截断，由 Widget 渲染区域自然裁剪
- **历史溢出**: 超过 MAX_HISTORY 时自动移除最早条目，保证 Vec 不无限增长
- **draft 生命周期**: submit() 会清空 draft；history_down 到底部时恢复 draft 并清空；直接输入新字符不影响 draft（仍在历史浏览模式时修改 content）
- **极小渲染区域**: Widget 在 area.height < 3 或 area.width < 3 时仍能渲染（ratatui Block 内部处理），不 panic

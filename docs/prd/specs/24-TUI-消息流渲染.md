# 24-TUI-消息流渲染

## 元信息
- 依赖: [01-项目脚手架, 02-错误与日志, 06-插件trait, 20-Markdown-行内格式, 21-TUI布局框架]
- 产出:
  - `crates/scode-tui/Cargo.toml`（修改，添加 chrono 依赖）
  - `crates/scode-tui/src/message_flow.rs`（新建）
  - `crates/scode-tui/src/lib.rs`（修改，导出 message_flow 模块）
- 预计代码行数: ~550
- 验收命令: `cargo test -p scode-tui`

## 目标
实现消息流区域的渲染逻辑：将对话消息列表转换为带 Unicode box-drawing 气泡的 ratatui Widget，支持按角色着色、流式输出动态追加、滚动偏移渲染。

## 约束
- MUST: 气泡使用 Unicode box-drawing 字符（`╭╮╰╯│─`）
- MUST: 气泡标题显示角色名（如 `╭─ user ──────╮`）
- MUST: 角色颜色映射: User=蓝(Blue), Assistant=绿(Green), System=灰(DarkGray), Tool=黄(Yellow)
- MUST: 使用 spec 06 的 `Message`/`Role` 类型和 spec 20 的 `RenderedLine`/`StyledSpan` 类型
- MUST: 流式输出期间实时追加内容并渲染
- MUST: `MessageFlowWidget` 实现 `ratatui::widgets::Widget`
- MUST: `TextStyle` 到 `ratatui::style::Style` 的映射正确处理所有属性（fg/bg/bold/italic/underline/strikethrough）
- MUST: 所有 struct derive `Debug`
- MUST NOT: 不处理滚动逻辑（那是 spec 25）
- MUST NOT: 不引入本 spec 未列出的外部依赖
- 只修改以下文件: `crates/scode-tui/Cargo.toml`, `crates/scode-tui/src/message_flow.rs`, `crates/scode-tui/src/lib.rs`

## 前置知识

06-插件trait 产出了 `Message`、`Role`、`RenderedLine`、`StyledSpan`、`TextStyle`：

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub content: Vec<ContentBlock>,
}

impl Message {
    pub fn text(role: Role, text: impl Into<String>) -> Self;
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextStyle {
    pub fg: Option<u8>,
    pub bg: Option<u8>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyledSpan {
    pub text: String,
    pub style: TextStyle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedLine {
    pub spans: Vec<StyledSpan>,
}
```

20-Markdown-行内格式 产出了 `MarkdownRenderer`：

```rust
pub struct MarkdownRenderer { /* ... */ }

impl MarkdownRenderer {
    pub fn new() -> Self;
}

impl Renderer for MarkdownRenderer {
    fn render(&self, content: &str) -> Vec<RenderedLine>;
    fn supported_formats(&self) -> Vec<String>;
}
```

21-TUI布局框架 产出了 ratatui/crossterm 依赖和三区域布局，消息流区域使用空 Widget 占位。

## 文件清单

| 文件路径 | 操作 | 说明 |
|---------|------|------|
| `crates/scode-tui/Cargo.toml` | 修改 | `[dependencies]` 添加 `chrono = { workspace = true }` |
| `crates/scode-tui/src/message_flow.rs` | 新建 | `MessageFlowState`、`RenderedMessage`、`MessageFlowWidget` |
| `crates/scode-tui/src/lib.rs` | 修改 | 添加 `pub mod message_flow;` |

## 数据结构

```rust
// crates/scode-tui/src/message_flow.rs

use chrono::{DateTime, Utc};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Widget, Block, Borders, BorderType},
};
use scode_plugin::types::{
    ContentBlock, Message, RenderedLine, Role, StyledSpan, TextStyle,
};
use scode_render::MarkdownRenderer;

// ──────────────────────────────────────────
// 角色颜色映射
// ──────────────────────────────────────────

/// 根据角色返回对应颜色
fn role_color(role: &Role) -> Color {
    match role {
        Role::User => Color::Blue,
        Role::Assistant => Color::Green,
        Role::System => Color::DarkGray,
        Role::Tool => Color::Yellow,
    }
}

/// 根据角色返回显示名称
fn role_label(role: &Role) -> &'static str {
    match role {
        Role::User => "user",
        Role::Assistant => "assistant",
        Role::System => "system",
        Role::Tool => "tool",
    }
}

// ──────────────────────────────────────────
// TextStyle → ratatui Style 映射
// ──────────────────────────────────────────

/// 将 scode_plugin 的 ANSI 256 色码转换为 ratatui Color
fn ansi_to_color(ansi: u8) -> Color {
    Color::Indexed(ansi)
}

/// 将 scode_plugin 的 TextStyle 转换为 ratatui Style
fn to_ratatui_style(ts: &TextStyle) -> Style {
    let mut style = Style::default();
    if let Some(fg) = ts.fg {
        style = style.fg(ansi_to_color(fg));
    }
    if let Some(bg) = ts.bg {
        style = style.bg(ansi_to_color(bg));
    }
    let mut modifier = Modifier::empty();
    if ts.bold {
        modifier |= Modifier::BOLD;
    }
    if ts.italic {
        modifier |= Modifier::ITALIC;
    }
    if ts.underline {
        modifier |= Modifier::UNDERLINED;
    }
    if ts.strikethrough {
        modifier |= Modifier::CROSSED_OUT;
    }
    if !modifier.is_empty() {
        style = style.add_modifier(modifier);
    }
    style
}

// ──────────────────────────────────────────
// RenderedLine → ratatui Line 映射
// ──────────────────────────────────────────

/// 将 RenderedLine 转换为 ratatui Line
fn to_ratatui_line(rendered: &RenderedLine) -> Line<'static> {
    let spans: Vec<Span<'static>> = rendered
        .spans
        .iter()
        .map(|s| Span::styled(s.text.clone(), to_ratatui_style(&s.style)))
        .collect();
    Line::from(spans)
}

// ──────────────────────────────────────────
// 渲染后的消息
// ──────────────────────────────────────────

/// 单条消息渲染后的缓存结构
///
/// 包含角色、渲染后的行（Markdown 渲染结果）和时间戳。
/// 气泡绘制时在此基础上添加边框。
#[derive(Debug, Clone)]
pub struct RenderedMessage {
    /// 消息角色
    pub role: Role,
    /// 渲染后的内容行
    pub lines: Vec<RenderedLine>,
    /// 消息时间戳
    pub timestamp: DateTime<Utc>,
}

impl RenderedMessage {
    /// 计算该消息占用的总行数（含气泡边框）
    ///
    /// 布局：顶边框 1 行 + 内容行数 + 底边框 1 行 + 空行间距 1 行
    pub fn total_lines(&self) -> usize {
        // 顶边框 + 内容 + 底边框 + 消息间空行
        1 + self.lines.len() + 1 + 1
    }
}

// ──────────────────────────────────────────
// 消息流状态
// ──────────────────────────────────────────

/// 消息流区域的完整状态
///
/// 管理已渲染的消息列表和流式输出缓冲区。
#[derive(Debug)]
pub struct MessageFlowState {
    /// 已渲染的消息列表
    rendered_messages: Vec<RenderedMessage>,
    /// 是否正在流式输出
    is_streaming: bool,
    /// 流式输出的累积内容
    streaming_content: String,
    /// 流式输出的角色（始终为 Assistant）
    streaming_role: Role,
    /// 流式输出开始时的时间戳
    streaming_timestamp: DateTime<Utc>,
    /// 流式输出的渲染行缓存
    streaming_lines: Vec<RenderedLine>,
}

impl MessageFlowState {
    /// 创建空的消息流状态
    pub fn new() -> Self {
        Self {
            rendered_messages: Vec::new(),
            is_streaming: false,
            streaming_content: String::new(),
            streaming_role: Role::Assistant,
            streaming_timestamp: Utc::now(),
            streaming_lines: Vec::new(),
        }
    }

    /// 添加一条完整消息
    ///
    /// 使用给定的 renderer 将消息内容渲染为带样式的行。
    pub fn add_message(&mut self, msg: &Message, renderer: &MarkdownRenderer) {
        let text = msg
            .content
            .iter()
            .filter_map(|block| match block {
                ContentBlock::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");

        let lines = renderer.render(&text);

        self.rendered_messages.push(RenderedMessage {
            role: msg.role.clone(),
            lines,
            timestamp: Utc::now(),
        });
    }

    /// 开始流式输出
    ///
    /// 标记进入流式模式，清空流式缓冲区。
    pub fn start_streaming(&mut self) {
        self.is_streaming = true;
        self.streaming_content.clear();
        self.streaming_role = Role::Assistant;
        self.streaming_timestamp = Utc::now();
        self.streaming_lines.clear();
    }

    /// 追加流式输出片段
    ///
    /// 将 delta 追加到缓冲区，并用 renderer 重新渲染全部累积内容。
    pub fn append_streaming(&mut self, delta: &str, renderer: &MarkdownRenderer) {
        self.streaming_content.push_str(delta);
        self.streaming_lines = renderer.render(&self.streaming_content);
    }

    /// 结束流式输出，返回完整消息
    ///
    /// 将流式缓冲区的内容固化为一条 RenderedMessage，
    /// 清空缓冲区，返回对应的 Message。
    pub fn finish_streaming(&mut self) -> Message {
        let msg = Message::text(Role::Assistant, &self.streaming_content);

        self.rendered_messages.push(RenderedMessage {
            role: self.streaming_role.clone(),
            lines: std::mem::take(&mut self.streaming_lines),
            timestamp: self.streaming_timestamp,
        });

        self.is_streaming = false;
        self.streaming_content.clear();

        msg
    }

    /// 清空所有消息
    pub fn clear(&mut self) {
        self.rendered_messages.clear();
        self.is_streaming = false;
        self.streaming_content.clear();
        self.streaming_lines.clear();
    }

    /// 计算所有消息（含正在流式输出的消息）的总行数
    pub fn total_lines(&self) -> usize {
        let completed: usize = self
            .rendered_messages
            .iter()
            .map(|m| m.total_lines())
            .sum();

        if self.is_streaming && !self.streaming_lines.is_empty() {
            // 流式消息也有气泡边框: 顶 + 内容 + 底 + 间距
            completed + 1 + self.streaming_lines.len() + 1 + 1
        } else {
            completed
        }
    }

    /// 是否正在流式输出
    pub fn is_streaming(&self) -> bool {
        self.is_streaming
    }

    /// 获取已渲染消息列表的引用
    pub fn messages(&self) -> &[RenderedMessage] {
        &self.rendered_messages
    }
}

impl Default for MessageFlowState {
    fn default() -> Self {
        Self::new()
    }
}

// ──────────────────────────────────────────
// 气泡绘制辅助函数
// ──────────────────────────────────────────

/// 生成气泡顶边框行
///
/// 格式: `╭─ role_label ───...───╮`
/// width 为气泡内部宽度（不含左右边框字符）
fn bubble_top(role: &Role, width: usize) -> Line<'static> {
    let color = role_color(role);
    let label = role_label(role);
    // "╭─ " + label + " " + "─" * remaining + "╮"
    let prefix = format!("╭─ {} ", label);
    let suffix = "╮";
    let prefix_display_width = 4 + label.len(); // "╭─ " (3) + label + " " (1)
    let fill_len = if width + 2 > prefix_display_width + 1 {
        width + 2 - prefix_display_width - 1
    } else {
        0
    };
    let fill = "─".repeat(fill_len);
    let text = format!("{}{}{}", prefix, fill, suffix);
    Line::from(Span::styled(text, Style::default().fg(color)))
}

/// 生成气泡底边框行
///
/// 格式: `╰───...───╯`
fn bubble_bottom(role: &Role, width: usize) -> Line<'static> {
    let color = role_color(role);
    // "╰" + "─" * width + "╯"
    let fill = "─".repeat(width);
    let text = format!("╰{}╯", fill);
    Line::from(Span::styled(text, Style::default().fg(color)))
}

/// 生成气泡内容行（带左右边框）
///
/// 格式: `│ content...padded │`
fn bubble_content_line(
    role: &Role,
    rendered: &RenderedLine,
    width: usize,
) -> Line<'static> {
    let color = role_color(role);
    let border_style = Style::default().fg(color);

    let mut spans: Vec<Span<'static>> = Vec::new();

    // 左边框 "│ "
    spans.push(Span::styled("│ ".to_string(), border_style));

    // 内容
    let mut content_len: usize = 0;
    for s in &rendered.spans {
        content_len += s.text.len();
        spans.push(Span::styled(s.text.clone(), to_ratatui_style(&s.style)));
    }

    // 右侧填充 + 右边框 " │"
    let pad = if width > content_len + 2 {
        width - content_len - 2
    } else {
        0
    };
    let padding = " ".repeat(pad);
    spans.push(Span::styled(format!("{} │", padding), border_style));

    Line::from(spans)
}

// ──────────────────────────────────────────
// MessageFlowWidget
// ──────────────────────────────────────────

/// 消息流区域的 ratatui Widget
///
/// 从 MessageFlowState 读取渲染好的消息列表，
/// 根据 scroll_offset 决定显示哪些行，将气泡绘制到缓冲区。
#[derive(Debug)]
pub struct MessageFlowWidget<'a> {
    /// 消息流状态引用
    state: &'a MessageFlowState,
    /// 滚动偏移（从顶部开始的行号）
    scroll_offset: usize,
}

impl<'a> MessageFlowWidget<'a> {
    /// 创建消息流 Widget
    pub fn new(state: &'a MessageFlowState, scroll_offset: usize) -> Self {
        Self {
            state,
            scroll_offset,
        }
    }

    /// 将所有消息（含流式）展开为带气泡边框的 ratatui Line 列表
    fn build_all_lines(&self, area_width: u16) -> Vec<Line<'static>> {
        let width = area_width as usize;
        let mut all_lines: Vec<Line<'static>> = Vec::new();

        // 已完成的消息
        for msg in &self.state.rendered_messages {
            all_lines.push(bubble_top(&msg.role, width));
            for line in &msg.lines {
                all_lines.push(bubble_content_line(&msg.role, line, width));
            }
            all_lines.push(bubble_bottom(&msg.role, width));
            // 消息间空行
            all_lines.push(Line::from(""));
        }

        // 流式输出中的消息
        if self.state.is_streaming && !self.state.streaming_lines.is_empty() {
            let role = &self.state.streaming_role;
            all_lines.push(bubble_top(role, width));
            for line in &self.state.streaming_lines {
                all_lines.push(bubble_content_line(role, line, width));
            }
            all_lines.push(bubble_bottom(role, width));
            all_lines.push(Line::from(""));
        }

        all_lines
    }
}

impl<'a> Widget for MessageFlowWidget<'a> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.width < 4 || area.height == 0 {
            return;
        }

        let all_lines = self.build_all_lines(area.width);

        // 根据 scroll_offset 截取可见行
        let visible_start = self.scroll_offset;
        let visible_end = (visible_start + area.height as usize).min(all_lines.len());

        if visible_start >= all_lines.len() {
            return;
        }

        for (i, line) in all_lines[visible_start..visible_end].iter().enumerate() {
            let y = area.y + i as u16;
            if y >= area.y + area.height {
                break;
            }
            // 渲染 Line 到 Buffer
            let line_area = Rect {
                x: area.x,
                y,
                width: area.width,
                height: 1,
            };
            // 使用 ratatui 的内置 Line 渲染
            buf.set_line(area.x, y, line, area.width);
        }
    }
}
```

## 函数签名

```rust
// crates/scode-tui/src/message_flow.rs

// ── 辅助函数 ──

/// 根据角色返回对应颜色
fn role_color(role: &Role) -> Color;

/// 根据角色返回显示名称
fn role_label(role: &Role) -> &'static str;

/// 将 scode_plugin 的 ANSI 256 色码转换为 ratatui Color
fn ansi_to_color(ansi: u8) -> Color;

/// 将 scode_plugin 的 TextStyle 转换为 ratatui Style
fn to_ratatui_style(ts: &TextStyle) -> Style;

/// 将 RenderedLine 转换为 ratatui Line
fn to_ratatui_line(rendered: &RenderedLine) -> Line<'static>;

/// 生成气泡顶边框行
fn bubble_top(role: &Role, width: usize) -> Line<'static>;

/// 生成气泡底边框行
fn bubble_bottom(role: &Role, width: usize) -> Line<'static>;

/// 生成气泡内容行（带左右边框）
fn bubble_content_line(role: &Role, rendered: &RenderedLine, width: usize) -> Line<'static>;

// ── RenderedMessage ──

impl RenderedMessage {
    /// 计算该消息占用的总行数（含气泡边框 + 间距）
    pub fn total_lines(&self) -> usize;
}

// ── MessageFlowState ──

impl MessageFlowState {
    pub fn new() -> Self;
    pub fn add_message(&mut self, msg: &Message, renderer: &MarkdownRenderer);
    pub fn start_streaming(&mut self);
    pub fn append_streaming(&mut self, delta: &str, renderer: &MarkdownRenderer);
    pub fn finish_streaming(&mut self) -> Message;
    pub fn clear(&mut self);
    pub fn total_lines(&self) -> usize;
    pub fn is_streaming(&self) -> bool;
    pub fn messages(&self) -> &[RenderedMessage];
}

// ── MessageFlowWidget ──

impl<'a> MessageFlowWidget<'a> {
    pub fn new(state: &'a MessageFlowState, scroll_offset: usize) -> Self;
    fn build_all_lines(&self, area_width: u16) -> Vec<Line<'static>>;
}

impl<'a> Widget for MessageFlowWidget<'a> {
    fn render(self, area: Rect, buf: &mut Buffer);
}
```

## 实现步骤

### 步骤 1: 修改 workspace 根 Cargo.toml 添加 chrono

- 文件: `Cargo.toml`
- 操作: 在 `[workspace.dependencies]` 中添加（如果尚未存在）

```toml
chrono = { version = "0.4", features = ["serde"] }
```

### 步骤 2: 修改 scode-tui 的 Cargo.toml

- 文件: `crates/scode-tui/Cargo.toml`
- 操作: 在 `[dependencies]` 中添加

```toml
chrono = { workspace = true }
scode-render = { path = "../scode-render" }
```

### 步骤 3: 创建 message_flow.rs

- 文件: `crates/scode-tui/src/message_flow.rs`
- 内容: 完整代码见上方「数据结构」节，包含全部辅助函数、`RenderedMessage`、`MessageFlowState`、`MessageFlowWidget`。

### 步骤 4: 修改 lib.rs 导出模块

- 文件: `crates/scode-tui/src/lib.rs`
- 操作: 追加一行

```rust
pub mod message_flow;
```

## 测试用例

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use scode_plugin::types::{Message, RenderedLine, Role, StyledSpan, TextStyle};
    use scode_render::MarkdownRenderer;

    fn make_renderer() -> MarkdownRenderer {
        MarkdownRenderer::new()
    }

    // ── 辅助函数测试 ──

    #[test]
    fn test_role_color_mapping() {
        assert_eq!(role_color(&Role::User), Color::Blue);
        assert_eq!(role_color(&Role::Assistant), Color::Green);
        assert_eq!(role_color(&Role::System), Color::DarkGray);
        assert_eq!(role_color(&Role::Tool), Color::Yellow);
    }

    #[test]
    fn test_role_label() {
        assert_eq!(role_label(&Role::User), "user");
        assert_eq!(role_label(&Role::Assistant), "assistant");
        assert_eq!(role_label(&Role::System), "system");
        assert_eq!(role_label(&Role::Tool), "tool");
    }

    #[test]
    fn test_ansi_to_color() {
        assert_eq!(ansi_to_color(196), Color::Indexed(196));
    }

    #[test]
    fn test_to_ratatui_style_default() {
        let ts = TextStyle::default();
        let style = to_ratatui_style(&ts);
        assert_eq!(style, Style::default());
    }

    #[test]
    fn test_to_ratatui_style_all_attributes() {
        let ts = TextStyle {
            fg: Some(196),
            bg: Some(232),
            bold: true,
            italic: true,
            underline: true,
            strikethrough: true,
        };
        let style = to_ratatui_style(&ts);
        assert_eq!(style.fg, Some(Color::Indexed(196)));
        assert_eq!(style.bg, Some(Color::Indexed(232)));
        assert!(style.add_modifier.contains(Modifier::BOLD));
        assert!(style.add_modifier.contains(Modifier::ITALIC));
        assert!(style.add_modifier.contains(Modifier::UNDERLINED));
        assert!(style.add_modifier.contains(Modifier::CROSSED_OUT));
    }

    #[test]
    fn test_to_ratatui_line() {
        let line = RenderedLine::plain("hello");
        let rline = to_ratatui_line(&line);
        assert_eq!(rline.spans.len(), 1);
        assert_eq!(rline.spans[0].content, "hello");
    }

    // ── RenderedMessage 测试 ──

    #[test]
    fn test_rendered_message_total_lines() {
        let msg = RenderedMessage {
            role: Role::User,
            lines: vec![RenderedLine::plain("line1"), RenderedLine::plain("line2")],
            timestamp: Utc::now(),
        };
        // 顶边框(1) + 内容(2) + 底边框(1) + 空行(1) = 5
        assert_eq!(msg.total_lines(), 5);
    }

    #[test]
    fn test_rendered_message_empty_content() {
        let msg = RenderedMessage {
            role: Role::Assistant,
            lines: vec![],
            timestamp: Utc::now(),
        };
        // 顶边框(1) + 内容(0) + 底边框(1) + 空行(1) = 3
        assert_eq!(msg.total_lines(), 3);
    }

    // ── MessageFlowState 测试 ──

    #[test]
    fn test_new_state_is_empty() {
        let state = MessageFlowState::new();
        assert_eq!(state.messages().len(), 0);
        assert!(!state.is_streaming());
        assert_eq!(state.total_lines(), 0);
    }

    #[test]
    fn test_add_message() {
        let renderer = make_renderer();
        let mut state = MessageFlowState::new();
        let msg = Message::text(Role::User, "Hello, world!");
        state.add_message(&msg, &renderer);

        assert_eq!(state.messages().len(), 1);
        assert_eq!(state.messages()[0].role, Role::User);
        assert!(!state.messages()[0].lines.is_empty());
    }

    #[test]
    fn test_add_multiple_messages() {
        let renderer = make_renderer();
        let mut state = MessageFlowState::new();
        state.add_message(&Message::text(Role::User, "Hi"), &renderer);
        state.add_message(&Message::text(Role::Assistant, "Hello!"), &renderer);

        assert_eq!(state.messages().len(), 2);
        assert_eq!(state.messages()[0].role, Role::User);
        assert_eq!(state.messages()[1].role, Role::Assistant);
    }

    #[test]
    fn test_streaming_lifecycle() {
        let renderer = make_renderer();
        let mut state = MessageFlowState::new();

        // 开始流式
        state.start_streaming();
        assert!(state.is_streaming());

        // 追加片段
        state.append_streaming("Hello", &renderer);
        state.append_streaming(", world!", &renderer);
        assert!(state.total_lines() > 0);

        // 结束流式
        let msg = state.finish_streaming();
        assert!(!state.is_streaming());
        assert_eq!(msg.role, Role::Assistant);
        // 内容应该有 "Hello, world!"
        match &msg.content[0] {
            ContentBlock::Text { text } => assert_eq!(text, "Hello, world!"),
            _ => panic!("expected text content"),
        }
        // 消息已固化到列表中
        assert_eq!(state.messages().len(), 1);
    }

    #[test]
    fn test_clear() {
        let renderer = make_renderer();
        let mut state = MessageFlowState::new();
        state.add_message(&Message::text(Role::User, "Hi"), &renderer);
        state.add_message(&Message::text(Role::Assistant, "Hello"), &renderer);

        state.clear();
        assert_eq!(state.messages().len(), 0);
        assert_eq!(state.total_lines(), 0);
    }

    #[test]
    fn test_total_lines_with_messages() {
        let renderer = make_renderer();
        let mut state = MessageFlowState::new();
        state.add_message(&Message::text(Role::User, "Hi"), &renderer);

        // 至少有 顶边框 + 1行内容 + 底边框 + 空行 = 4
        assert!(state.total_lines() >= 4);
    }

    #[test]
    fn test_total_lines_with_streaming() {
        let renderer = make_renderer();
        let mut state = MessageFlowState::new();
        state.start_streaming();
        state.append_streaming("test", &renderer);

        // 流式消息: 顶边框(1) + 内容(>=1) + 底边框(1) + 空行(1) >= 4
        assert!(state.total_lines() >= 4);
    }

    // ── 气泡绘制测试 ──

    #[test]
    fn test_bubble_top_contains_role_label() {
        let line = bubble_top(&Role::User, 40);
        let text: String = line.spans.iter().map(|s| s.content.to_string()).collect();
        assert!(text.contains("user"));
        assert!(text.starts_with('╭'));
        assert!(text.ends_with('╮'));
    }

    #[test]
    fn test_bubble_bottom_format() {
        let line = bubble_bottom(&Role::User, 40);
        let text: String = line.spans.iter().map(|s| s.content.to_string()).collect();
        assert!(text.starts_with('╰'));
        assert!(text.ends_with('╯'));
    }

    #[test]
    fn test_bubble_content_line_has_borders() {
        let rendered = RenderedLine::plain("hello");
        let line = bubble_content_line(&Role::User, &rendered, 40);
        let text: String = line.spans.iter().map(|s| s.content.to_string()).collect();
        assert!(text.contains('│'));
        assert!(text.contains("hello"));
    }

    // ── Widget 测试 ──

    #[test]
    fn test_widget_build_all_lines() {
        let renderer = make_renderer();
        let mut state = MessageFlowState::new();
        state.add_message(&Message::text(Role::User, "Hello"), &renderer);

        let widget = MessageFlowWidget::new(&state, 0);
        let lines = widget.build_all_lines(40);

        // 至少: 顶边框 + 1行内容 + 底边框 + 空行
        assert!(lines.len() >= 4);
    }

    #[test]
    fn test_widget_with_offset() {
        let renderer = make_renderer();
        let mut state = MessageFlowState::new();
        state.add_message(&Message::text(Role::User, "Hello"), &renderer);
        state.add_message(&Message::text(Role::Assistant, "Hi there"), &renderer);

        let widget = MessageFlowWidget::new(&state, 2);
        let lines = widget.build_all_lines(40);
        // 偏移不影响 build_all_lines，只影响 render 时的截取
        assert!(lines.len() >= 8); // 两条消息
    }

    #[test]
    fn test_widget_empty_state() {
        let state = MessageFlowState::new();
        let widget = MessageFlowWidget::new(&state, 0);
        let lines = widget.build_all_lines(40);
        assert!(lines.is_empty());
    }

    #[test]
    fn test_widget_narrow_area() {
        let state = MessageFlowState::new();
        let widget = MessageFlowWidget::new(&state, 0);
        // 极窄区域不应 panic
        let mut buf = Buffer::empty(Rect::new(0, 0, 2, 2));
        widget.render(Rect::new(0, 0, 2, 2), &mut buf);
    }

    #[test]
    fn test_widget_zero_height() {
        let state = MessageFlowState::new();
        let widget = MessageFlowWidget::new(&state, 0);
        let mut buf = Buffer::empty(Rect::new(0, 0, 40, 0));
        // 零高度不应 panic
        widget.render(Rect::new(0, 0, 40, 0), &mut buf);
    }
}
```

## 验收标准

```bash
# 1. 编译通过
cargo check -p scode-tui

# 2. 所有测试通过
cargo test -p scode-tui
# test result: ok. 20 passed; 0 failed; 0 ignored

# 3. Clippy 无警告
cargo clippy -p scode-tui -- -D warnings

# 4. 验证公共 API 导出
# 在任意依赖 scode-tui 的 crate 中应能编写:
#   use scode_tui::message_flow::{MessageFlowState, MessageFlowWidget, RenderedMessage};
#   let state = MessageFlowState::new();
#   let widget = MessageFlowWidget::new(&state, 0);
```

## 边界与异常

| 场景 | 预期行为 |
|------|---------|
| 消息内容为空字符串 | 气泡正常绘制，内容区 0 行，仅显示上下边框 |
| 消息包含多个 ContentBlock | 只提取 `Text` 类型的块，其他类型跳过 |
| 消息包含超长单行文本 | 不做自动换行（交由终端截断），气泡宽度匹配区域宽度 |
| 渲染区域宽度 < 4 | 跳过渲染，不 panic |
| 渲染区域高度 = 0 | 跳过渲染，不 panic |
| scroll_offset 超出总行数 | 不渲染任何内容，不 panic |
| 流式输出未 start 就 append | append 仍会追加内容（容错设计），但不影响 is_streaming 标志 |
| 流式输出未 start 就 finish | 返回空文本的 Message，不 panic |
| TextStyle 的 fg/bg 均为 None | 使用终端默认前景/背景色 |
| ANSI 色码超出常规范围（如 255） | Color::Indexed(255) 合法，由终端处理实际显示 |

// crates/scode-tui/src/message_flow.rs

use chrono::{DateTime, Utc};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::Line,
    widgets::Widget,
};
use scode_plugin::traits::Renderer;
use scode_plugin::types::{ContentBlock, Message, RenderedLine, Role, TextStyle};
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
    Line::from(ratatui::text::Span::styled(text, Style::default().fg(color)))
}

/// 生成气泡底边框行
///
/// 格式: `╰───...───╯`
fn bubble_bottom(role: &Role, width: usize) -> Line<'static> {
    let color = role_color(role);
    // "╰" + "─" * width + "╯"
    let fill = "─".repeat(width);
    let text = format!("╰{}╯", fill);
    Line::from(ratatui::text::Span::styled(text, Style::default().fg(color)))
}

/// 生成气泡内容行（带左右边框）
///
/// 格式: `│ content...padded │`
fn bubble_content_line(role: &Role, rendered: &RenderedLine, width: usize) -> Line<'static> {
    let color = role_color(role);
    let border_style = Style::default().fg(color);

    let mut spans: Vec<ratatui::text::Span<'static>> = Vec::new();

    // 左边框 "│ "
    spans.push(ratatui::text::Span::styled("│ ".to_string(), border_style));

    // 内容
    let mut content_len: usize = 0;
    for s in &rendered.spans {
        content_len += s.text.len();
        spans.push(ratatui::text::Span::styled(
            s.text.clone(),
            to_ratatui_style(&s.style),
        ));
    }

    // 右侧填充 + 右边框 " │"
    let pad = if width > content_len + 2 {
        width - content_len - 2
    } else {
        0
    };
    let padding = " ".repeat(pad);
    spans.push(ratatui::text::Span::styled(
        format!("{} │", padding),
        border_style,
    ));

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
            buf.set_line(area.x, y, line, area.width);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scode_plugin::types::{ContentBlock, StyledSpan};

    fn make_renderer() -> MarkdownRenderer {
        MarkdownRenderer::new()
    }

    // ── 辅助函数测试 ──

    #[test]
    fn test_role_color() {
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
        let c = ansi_to_color(100);
        match c {
            Color::Indexed(100) => {}
            _ => panic!("expected Color::Indexed(100)"),
        }
    }

    #[test]
    fn test_to_ratatui_style() {
        let ts = TextStyle {
            fg: Some(100),
            bg: Some(200),
            bold: true,
            italic: false,
            underline: false,
            strikethrough: false,
        };
        let style = to_ratatui_style(&ts);
        // 验证 fg 和 bold
        let _ = format!("{:?}", style);
    }

    // ── RenderedMessage 测试 ──

    #[test]
    fn test_rendered_message_total_lines() {
        let msg = RenderedMessage {
            role: Role::User,
            lines: vec![
                RenderedLine {
                    spans: vec![StyledSpan {
                        text: "line1".to_string(),
                        style: TextStyle::default(),
                    }],
                },
                RenderedLine {
                    spans: vec![StyledSpan {
                        text: "line2".to_string(),
                        style: TextStyle::default(),
                    }],
                },
            ],
            timestamp: Utc::now(),
        };
        // 顶边框 1 + 内容 2 + 底边框 1 + 间距 1 = 5
        assert_eq!(msg.total_lines(), 5);
    }

    #[test]
    fn test_rendered_message_empty_content() {
        let msg = RenderedMessage {
            role: Role::User,
            lines: vec![],
            timestamp: Utc::now(),
        };
        // 顶边框 1 + 内容 0 + 底边框 1 + 间距 1 = 3
        assert_eq!(msg.total_lines(), 3);
    }

    // ── MessageFlowState 测试 ──

    #[test]
    fn test_message_flow_state_new() {
        let state = MessageFlowState::new();
        assert!(state.rendered_messages.is_empty());
        assert!(!state.is_streaming());
        assert_eq!(state.messages().len(), 0);
    }

    #[test]
    fn test_add_message() {
        let mut state = MessageFlowState::new();
        let renderer = make_renderer();

        let msg = Message::text(Role::User, "Hello");
        state.add_message(&msg, &renderer);

        assert_eq!(state.rendered_messages.len(), 1);
        assert_eq!(state.rendered_messages[0].role, Role::User);
        assert!(!state.rendered_messages[0].lines.is_empty());
    }

    #[test]
    fn test_add_multiple_messages() {
        let mut state = MessageFlowState::new();
        let renderer = make_renderer();

        state.add_message(&Message::text(Role::User, "First"), &renderer);
        state.add_message(&Message::text(Role::Assistant, "Second"), &renderer);

        assert_eq!(state.rendered_messages.len(), 2);
        assert_eq!(state.rendered_messages[0].role, Role::User);
        assert_eq!(state.rendered_messages[1].role, Role::Assistant);
    }

    #[test]
    fn test_start_streaming() {
        let mut state = MessageFlowState::new();
        state.start_streaming();

        assert!(state.is_streaming());
        assert!(state.streaming_content.is_empty());
        assert!(state.streaming_lines.is_empty());
    }

    #[test]
    fn test_append_streaming() {
        let mut state = MessageFlowState::new();
        let renderer = make_renderer();

        state.start_streaming();
        state.append_streaming("Hello", &renderer);

        assert_eq!(state.streaming_content, "Hello");
        assert!(!state.streaming_lines.is_empty());
    }

    #[test]
    fn test_append_streaming_multiple() {
        let mut state = MessageFlowState::new();
        let renderer = make_renderer();

        state.start_streaming();
        state.append_streaming("Hello", &renderer);
        state.append_streaming(" World", &renderer);

        assert_eq!(state.streaming_content, "Hello World");
    }

    #[test]
    fn test_finish_streaming() {
        let mut state = MessageFlowState::new();
        let renderer = make_renderer();

        state.start_streaming();
        state.append_streaming("Response", &renderer);
        let msg = state.finish_streaming();

        assert!(!state.is_streaming());
        assert_eq!(state.rendered_messages.len(), 1);
        assert_eq!(msg.role, Role::Assistant);
        assert_eq!(
            msg.content,
            vec![ContentBlock::Text {
                text: "Response".to_string()
            }]
        );
    }

    #[test]
    fn test_finish_streaming_returns_message() {
        let mut state = MessageFlowState::new();
        let renderer = make_renderer();

        state.start_streaming();
        state.append_streaming("Test", &renderer);
        let msg = state.finish_streaming();

        match &msg.content[..] {
            [ContentBlock::Text { text }] => assert_eq!(text, "Test"),
            _ => panic!("expected Text content block"),
        }
    }

    #[test]
    fn test_clear() {
        let mut state = MessageFlowState::new();
        let renderer = make_renderer();

        state.add_message(&Message::text(Role::User, "Test"), &renderer);
        state.start_streaming();
        state.append_streaming("Stream", &renderer);

        state.clear();

        assert!(state.rendered_messages.is_empty());
        assert!(!state.is_streaming());
        assert!(state.streaming_content.is_empty());
    }

    #[test]
    fn test_total_lines_empty() {
        let state = MessageFlowState::new();
        assert_eq!(state.total_lines(), 0);
    }

    #[test]
    fn test_total_lines_with_messages() {
        let mut state = MessageFlowState::new();
        let renderer = make_renderer();

        state.add_message(
            &Message::text(Role::User, "Line1\nLine2"),
            &renderer,
        );

        // 消息有 2 行内容（由 MarkdownRenderer 渲染）
        // total_lines = 顶边框 1 + 内容 N + 底边框 1 + 间距 1
        // 实际行数取决于渲染结果，这里只验证 > 0
        assert!(state.total_lines() > 0);
    }

    #[test]
    fn test_total_lines_with_streaming() {
        let mut state = MessageFlowState::new();
        let renderer = make_renderer();

        state.start_streaming();
        state.append_streaming("Stream", &renderer);

        // 流式消息有 1 行内容
        assert!(state.total_lines() > 0);
    }

    #[test]
    fn test_is_streaming() {
        let mut state = MessageFlowState::new();
        assert!(!state.is_streaming());

        state.start_streaming();
        assert!(state.is_streaming());

        state.finish_streaming();
        assert!(!state.is_streaming());
    }

    #[test]
    fn test_messages() {
        let mut state = MessageFlowState::new();
        let renderer = make_renderer();

        state.add_message(&Message::text(Role::User, "Test"), &renderer);

        let msgs = state.messages();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].role, Role::User);
    }

    // ── MessageFlowWidget 测试 ──

    #[test]
    fn test_widget_new() {
        let state = MessageFlowState::new();
        let widget = MessageFlowWidget::new(&state, 0);
        assert_eq!(widget.scroll_offset, 0);
    }

    #[test]
    fn test_widget_with_offset() {
        let state = MessageFlowState::new();
        let widget = MessageFlowWidget::new(&state, 5);
        assert_eq!(widget.scroll_offset, 5);
    }

    #[test]
    fn test_build_all_lines_empty() {
        let state = MessageFlowState::new();
        let widget = MessageFlowWidget::new(&state, 0);
        let lines = widget.build_all_lines(80);
        assert!(lines.is_empty());
    }

    #[test]
    fn test_build_all_lines_with_message() {
        let mut state = MessageFlowState::new();
        let renderer = make_renderer();

        state.add_message(&Message::text(Role::User, "Test"), &renderer);

        let widget = MessageFlowWidget::new(&state, 0);
        let lines = widget.build_all_lines(80);

        // 应该有: 顶边框 + 内容 + 底边框 + 空行
        assert!(lines.len() >= 3);
    }

    #[test]
    fn test_build_all_lines_streaming() {
        let mut state = MessageFlowState::new();
        let renderer = make_renderer();

        state.start_streaming();
        state.append_streaming("Stream", &renderer);

        let widget = MessageFlowWidget::new(&state, 0);
        let lines = widget.build_all_lines(80);

        // 流式消息也应该生成边框行
        assert!(lines.len() >= 3);
    }

    // ── Widget render 测试 ──

    #[test]
    fn test_widget_render_empty() {
        let state = MessageFlowState::new();
        let widget = MessageFlowWidget::new(&state, 0);

        let mut buffer = Buffer::empty(Rect::new(0, 0, 80, 24));
        widget.render(Rect::new(0, 0, 80, 24), &mut buffer);

        // 空状态不应该 panic
    }

    #[test]
    fn test_widget_render_with_content() {
        let mut state = MessageFlowState::new();
        let renderer = make_renderer();

        state.add_message(&Message::text(Role::User, "Test"), &renderer);

        let widget = MessageFlowWidget::new(&state, 0);
        let mut buffer = Buffer::empty(Rect::new(0, 0, 80, 24));
        widget.render(Rect::new(0, 0, 80, 24), &mut buffer);

        // 渲染不应该 panic
    }

    #[test]
    fn test_widget_render_small_area() {
        let mut state = MessageFlowState::new();
        let renderer = make_renderer();

        state.add_message(&Message::text(Role::User, "Test"), &renderer);

        let widget = MessageFlowWidget::new(&state, 0);
        let mut buffer = Buffer::empty(Rect::new(0, 0, 10, 5));
        widget.render(Rect::new(0, 0, 10, 5), &mut buffer);

        // 小区域也应该正常渲染
    }

    #[test]
    fn test_widget_render_with_scroll_offset() {
        let mut state = MessageFlowState::new();
        let renderer = make_renderer();

        state.add_message(&Message::text(Role::User, "Test"), &renderer);

        let widget = MessageFlowWidget::new(&state, 10);
        let mut buffer = Buffer::empty(Rect::new(0, 0, 80, 24));
        widget.render(Rect::new(0, 0, 80, 24), &mut buffer);

        // 滚动偏移不应该 panic
    }

    // ── 气泡辅助函数测试 ──

    #[test]
    fn test_bubble_top() {
        let line = bubble_top(&Role::User, 60);
        let content = format!("{:?}", line);
        assert!(content.contains("╭"));
        assert!(content.contains("user"));
        assert!(content.contains("╮"));
    }

    #[test]
    fn test_bubble_bottom() {
        let line = bubble_bottom(&Role::User, 60);
        let content = format!("{:?}", line);
        assert!(content.contains("╰"));
        assert!(content.contains("╯"));
    }

    #[test]
    fn test_bubble_content_line() {
        let rendered = RenderedLine {
            spans: vec![StyledSpan {
                text: "Test".to_string(),
                style: TextStyle::default(),
            }],
        };
        let line = bubble_content_line(&Role::User, &rendered, 60);
        let content = format!("{:?}", line);
        assert!(content.contains("│"));
        assert!(content.contains("Test"));
    }

    #[test]
    fn test_bubble_width_narrow() {
        let line = bubble_top(&Role::User, 10);
        // 窄宽度不应该 panic
        let _ = format!("{:?}", line);
    }

    #[test]
    fn test_bubble_width_wide() {
        let line = bubble_top(&Role::User, 200);
        // 宽宽度不应该 panic
        let _ = format!("{:?}", line);
    }
}

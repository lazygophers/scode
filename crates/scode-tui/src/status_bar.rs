// crates/scode-tui/src/status_bar.rs

use std::fmt;

use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    text::{Line, Span},
    widgets::Widget,
};
use scode_core::bus::BusEvent;

// ──────────────────────────────────────────
// 版本常量
// ──────────────────────────────────────────

/// 编译时从环境变量读取的版本号
const VERSION: &str = env!("SCODE_VERSION");

/// 段分隔符
const SEPARATOR: &str = " │ ";

// ──────────────────────────────────────────
// StatusIndicator
// ──────────────────────────────────────────

/// 状态栏运行状态指示
///
/// 每种状态对应不同颜色：
/// - Ready: 绿色，表示空闲等待输入
/// - Thinking: 蓝色，表示 LLM 正在生成
/// - Retrying: 黄色，表示请求失败正在重试
/// - Error: 红色，表示出现错误
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusIndicator {
    /// 就绪，等待用户输入
    Ready,
    /// 正在思考（LLM 生成中）
    Thinking,
    /// 正在重试：当前第 attempt 次，最多 max 次
    Retrying { attempt: u32, max: u32 },
    /// 出现错误
    Error(String),
}

impl fmt::Display for StatusIndicator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StatusIndicator::Ready => write!(f, "Ready"),
            StatusIndicator::Thinking => write!(f, "Thinking..."),
            StatusIndicator::Retrying { attempt, max } => {
                write!(f, "Retrying ({}/{})", attempt, max)
            }
            StatusIndicator::Error(msg) => write!(f, "Error: {}", msg),
        }
    }
}

impl Default for StatusIndicator {
    fn default() -> Self {
        Self::Ready
    }
}

/// 获取状态指示器对应的前景色
fn status_color(status: &StatusIndicator) -> Color {
    match status {
        StatusIndicator::Ready => Color::Green,
        StatusIndicator::Thinking => Color::Blue,
        StatusIndicator::Retrying { .. } => Color::Yellow,
        StatusIndicator::Error(_) => Color::Red,
    }
}

// ──────────────────────────────────────────
// StatusBarState
// ──────────────────────────────────────────

/// 状态栏的数据状态
///
/// 由事件循环根据 BusEvent 更新。
#[derive(Debug, Clone)]
pub struct StatusBarState {
    /// 当前使用的模型名称
    pub model_name: String,
    /// 本次会话已消耗的 token 数量
    pub token_count: usize,
    /// 当前运行状态
    pub status: StatusIndicator,
}

impl StatusBarState {
    /// 创建默认状态栏状态
    pub fn new() -> Self {
        Self {
            model_name: String::from("none"),
            token_count: 0,
            status: StatusIndicator::Ready,
        }
    }

    /// 根据 BusEvent 更新状态栏
    ///
    /// 支持的事件：
    /// - `RetryProgress { attempt, max }` → 设置 `Retrying { attempt, max }`
    /// - `StatusUpdate { message }` → 解析 message：
    ///   - "ready" → Ready
    ///   - "thinking" → Thinking
    ///   - 其他 → Error(message)
    /// - `ModelChanged { model_id }` → 更新 model_name
    /// - 其他事件 → 忽略
    pub fn handle_bus_event(&mut self, event: &BusEvent) {
        match event {
            BusEvent::RetryProgress { attempt, max } => {
                self.status = StatusIndicator::Retrying {
                    attempt: *attempt,
                    max: *max,
                };
            }
            BusEvent::StatusUpdate { message } => {
                self.status = match message.as_str() {
                    "ready" => StatusIndicator::Ready,
                    "thinking" => StatusIndicator::Thinking,
                    other => StatusIndicator::Error(other.to_string()),
                };
            }
            BusEvent::ModelChanged { model_id } => {
                self.model_name = model_id.clone();
            }
            _ => {}
        }
    }
}

impl Default for StatusBarState {
    fn default() -> Self {
        Self::new()
    }
}

// ──────────────────────────────────────────
// Token 格式化
// ──────────────────────────────────────────

/// 格式化 token 数量为人类可读字符串
///
/// 规则：
/// - count < 1000 → 原样输出，如 "42"
/// - 1000 <= count < 1_000_000 → 保留一位小数 + "k"，如 "1.2k"
/// - count >= 1_000_000 → 保留一位小数 + "M"，如 "1.2M"
pub fn format_token_count(count: usize) -> String {
    if count >= 1_000_000 {
        format!("{:.1}M", count as f64 / 1_000_000.0)
    } else if count >= 1_000 {
        format!("{:.1}k", count as f64 / 1_000.0)
    } else {
        count.to_string()
    }
}

// ──────────────────────────────────────────
// StatusBarWidget
// ──────────────────────────────────────────

/// 状态栏 Widget
///
/// 渲染为单行：左侧显示 version + model，右侧显示 tokens + status。
/// 各段之间以 `│` 分隔。背景为深灰色。
pub struct StatusBarWidget<'a> {
    state: &'a StatusBarState,
}

impl<'a> StatusBarWidget<'a> {
    /// 从状态引用创建 Widget
    pub fn new(state: &'a StatusBarState) -> Self {
        Self { state }
    }
}

impl<'a> Widget for StatusBarWidget<'a> {
    /// 将状态栏渲染到指定区域
    ///
    /// 布局策略：
    /// 1. 构建左侧文本: "scode {version} │ {model}"
    /// 2. 构建右侧文本: "tokens: {count} │ {status}"
    /// 3. 左侧从 x=0 开始写入
    /// 4. 右侧从 x=(width - right_len) 开始写入
    /// 5. 中间空白自动填充背景色
    fn render(self, area: Rect, buf: &mut Buffer) {
        // 基础样式：白字深灰底
        let base_style = Style::default().fg(Color::White).bg(Color::DarkGray);

        // 先用背景色填充整行
        buf.set_style(area, base_style);

        // ── 构建左侧部分 ──
        let left_spans = vec![
            Span::styled(format!("scode {}", VERSION), base_style),
            Span::styled(SEPARATOR, base_style),
            Span::styled(self.state.model_name.clone(), base_style),
        ];

        // ── 构建右侧部分 ──
        let token_text = format!("tokens: {}", format_token_count(self.state.token_count));
        let status_text = self.state.status.to_string();
        let status_fg = status_color(&self.state.status);

        let right_spans = vec![
            Span::styled(token_text.clone(), base_style),
            Span::styled(SEPARATOR, base_style),
            Span::styled(
                status_text.clone(),
                Style::default().fg(status_fg).bg(Color::DarkGray),
            ),
        ];

        // ── 计算宽度 ──
        let left_line = Line::from(left_spans);
        let right_line = Line::from(right_spans);

        let _left_width: u16 = left_line
            .spans
            .iter()
            .map(|s| s.content.len() as u16)
            .sum();
        let right_width: u16 = right_line
            .spans
            .iter()
            .map(|s| s.content.len() as u16)
            .sum();

        // ── 渲染左侧（从左边缘开始）──
        let mut x = area.x;
        for span in &left_line.spans {
            let span_width = span.content.len() as u16;
            if x + span_width > area.x + area.width {
                break;
            }
            buf.set_string(x, area.y, &span.content, span.style);
            x += span_width;
        }

        // ── 渲染右侧（右对齐）──
        if right_width < area.width {
            let right_x = area.x + area.width - right_width;
            // 仅在不与左侧重叠时渲染
            if right_x >= x {
                let mut rx = right_x;
                for span in &right_line.spans {
                    let span_width = span.content.len() as u16;
                    buf.set_string(rx, area.y, &span.content, span.style);
                    rx += span_width;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    // ── format_token_count 测试 ──

    #[test]
    fn test_format_token_count_zero() {
        assert_eq!(format_token_count(0), "0");
    }

    #[test]
    fn test_format_token_count_small() {
        assert_eq!(format_token_count(1), "1");
        assert_eq!(format_token_count(42), "42");
        assert_eq!(format_token_count(999), "999");
    }

    #[test]
    fn test_format_token_count_thousands() {
        assert_eq!(format_token_count(1_000), "1.0k");
        assert_eq!(format_token_count(1_500), "1.5k");
        assert_eq!(format_token_count(10_000), "10.0k");
        assert_eq!(format_token_count(999_999), "1000.0k");
    }

    #[test]
    fn test_format_token_count_millions() {
        assert_eq!(format_token_count(1_000_000), "1.0M");
        assert_eq!(format_token_count(1_200_000), "1.2M");
        assert_eq!(format_token_count(10_500_000), "10.5M");
    }

    #[test]
    fn test_format_token_count_boundary_999() {
        // 999 应该原样输出
        assert_eq!(format_token_count(999), "999");
    }

    #[test]
    fn test_format_token_count_boundary_1000() {
        // 1000 应该输出 "1.0k"
        assert_eq!(format_token_count(1_000), "1.0k");
    }

    #[test]
    fn test_format_token_count_boundary_999999() {
        // 999999 还在 k 范围内
        assert_eq!(format_token_count(999_999), "1000.0k");
    }

    #[test]
    fn test_format_token_count_boundary_1000000() {
        // 1_000_000 进入 M 范围
        assert_eq!(format_token_count(1_000_000), "1.0M");
    }

    // ── StatusIndicator 测试 ──

    #[test]
    fn test_status_indicator_display_ready() {
        let s = StatusIndicator::Ready;
        assert_eq!(s.to_string(), "Ready");
    }

    #[test]
    fn test_status_indicator_display_thinking() {
        let s = StatusIndicator::Thinking;
        assert_eq!(s.to_string(), "Thinking...");
    }

    #[test]
    fn test_status_indicator_display_retrying() {
        let s = StatusIndicator::Retrying { attempt: 2, max: 5 };
        assert_eq!(s.to_string(), "Retrying (2/5)");
    }

    #[test]
    fn test_status_indicator_display_error() {
        let s = StatusIndicator::Error("network timeout".to_string());
        assert_eq!(s.to_string(), "Error: network timeout");
    }

    #[test]
    fn test_status_indicator_default() {
        let s = StatusIndicator::default();
        assert_eq!(s, StatusIndicator::Ready);
    }

    // ── status_color 测试 ──

    #[test]
    fn test_status_color_ready() {
        assert_eq!(status_color(&StatusIndicator::Ready), Color::Green);
    }

    #[test]
    fn test_status_color_thinking() {
        assert_eq!(status_color(&StatusIndicator::Thinking), Color::Blue);
    }

    #[test]
    fn test_status_color_retrying() {
        let s = StatusIndicator::Retrying { attempt: 1, max: 3 };
        assert_eq!(status_color(&s), Color::Yellow);
    }

    #[test]
    fn test_status_color_error() {
        let s = StatusIndicator::Error("fail".to_string());
        assert_eq!(status_color(&s), Color::Red);
    }

    // ── StatusBarState 测试 ──

    #[test]
    fn test_status_bar_state_default() {
        let state = StatusBarState::new();
        assert_eq!(state.model_name, "none");
        assert_eq!(state.token_count, 0);
        assert_eq!(state.status, StatusIndicator::Ready);
    }

    // ── handle_bus_event 测试 ──

    #[test]
    fn test_handle_retry_progress() {
        let mut state = StatusBarState::new();
        state.handle_bus_event(&BusEvent::RetryProgress { attempt: 2, max: 5 });
        assert_eq!(
            state.status,
            StatusIndicator::Retrying { attempt: 2, max: 5 }
        );
    }

    #[test]
    fn test_handle_status_update_ready() {
        let mut state = StatusBarState::new();
        state.status = StatusIndicator::Thinking;
        state.handle_bus_event(&BusEvent::StatusUpdate {
            message: "ready".to_string(),
        });
        assert_eq!(state.status, StatusIndicator::Ready);
    }

    #[test]
    fn test_handle_status_update_thinking() {
        let mut state = StatusBarState::new();
        state.handle_bus_event(&BusEvent::StatusUpdate {
            message: "thinking".to_string(),
        });
        assert_eq!(state.status, StatusIndicator::Thinking);
    }

    #[test]
    fn test_handle_status_update_error() {
        let mut state = StatusBarState::new();
        state.handle_bus_event(&BusEvent::StatusUpdate {
            message: "rate limited".to_string(),
        });
        assert_eq!(
            state.status,
            StatusIndicator::Error("rate limited".to_string())
        );
    }

    #[test]
    fn test_handle_model_changed() {
        let mut state = StatusBarState::new();
        state.handle_bus_event(&BusEvent::ModelChanged {
            model_id: "claude-3-opus".to_string(),
        });
        assert_eq!(state.model_name, "claude-3-opus");
    }

    #[test]
    fn test_handle_unrelated_event_ignored() {
        let mut state = StatusBarState::new();
        let original = state.clone();
        state.handle_bus_event(&BusEvent::Shutdown);
        assert_eq!(state.model_name, original.model_name);
        assert_eq!(state.token_count, original.token_count);
        assert_eq!(state.status, original.status);
    }

    // ── StatusBarWidget 渲染测试 ──

    #[test]
    fn test_widget_renders_without_panic() {
        let backend = TestBackend::new(80, 1);
        let mut terminal = Terminal::new(backend).unwrap();

        let state = StatusBarState::new();

        terminal
            .draw(|frame| {
                let area = frame.area();
                let widget = StatusBarWidget::new(&state);
                frame.render_widget(widget, area);
            })
            .unwrap();
    }

    #[test]
    fn test_widget_renders_with_all_status_variants() {
        let backend = TestBackend::new(120, 1);
        let mut terminal = Terminal::new(backend).unwrap();

        let variants = vec![
            StatusIndicator::Ready,
            StatusIndicator::Thinking,
            StatusIndicator::Retrying { attempt: 1, max: 3 },
            StatusIndicator::Error("test error".to_string()),
        ];

        for status in variants {
            let state = StatusBarState {
                model_name: "test-model".to_string(),
                token_count: 42,
                status,
            };

            terminal
                .draw(|frame| {
                    let area = frame.area();
                    let widget = StatusBarWidget::new(&state);
                    frame.render_widget(widget, area);
                })
                .unwrap();
        }
    }

    #[test]
    fn test_widget_narrow_terminal_no_panic() {
        // 极窄终端不应 panic
        let backend = TestBackend::new(10, 1);
        let mut terminal = Terminal::new(backend).unwrap();

        let state = StatusBarState {
            model_name: "claude-3-opus".to_string(),
            token_count: 1_500_000,
            status: StatusIndicator::Error("very long error message here".to_string()),
        };

        terminal
            .draw(|frame| {
                let area = frame.area();
                let widget = StatusBarWidget::new(&state);
                frame.render_widget(widget, area);
            })
            .unwrap();
    }
}

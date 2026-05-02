# 22-TUI-状态栏

## 元信息
- 依赖: [01-项目脚手架, 02-错误与日志, 05-i18n框架, 08-消息总线, 21-TUI-布局框架]
- 产出:
  - `crates/scode-tui/Cargo.toml`（修改，无新增外部依赖）
  - `crates/scode-tui/src/status_bar.rs`（新建）
  - `crates/scode-tui/src/app.rs`（修改，App 添加 StatusBarState 字段）
  - `crates/scode-tui/src/layout.rs`（修改，状态栏占位替换为 StatusBarWidget）
  - `crates/scode-tui/src/lib.rs`（修改，导出 status_bar 模块）
- 预计代码行数: ~280
- 验收命令: `cargo test -p scode-tui`

## 目标

实现 TUI 状态栏组件：在终端顶部 1 行内显示版本号、当前模型名、token 计数和运行状态，并通过 BusEvent 实时更新状态。

## 约束
- MUST: 状态栏布局为 `scode {version} │ {model} │ tokens: {count} │ {status}`
- MUST: version 从 `env!("SCODE_VERSION")` 编译时读取
- MUST: token 数量格式化：<1000 原样，>=1000 用 "1.2k"，>=1_000_000 用 "1.2M"
- MUST: `format_token_count` 为独立公开函数，可单独测试
- MUST: 左对齐 version+model，右对齐 tokens+status，中间空格填充
- MUST: 状态颜色 — Ready 绿色、Thinking 蓝色、Retrying 黄色、Error 红色
- MUST: 从 BusEvent::RetryProgress 更新 Retrying 状态
- MUST: 从 BusEvent::StatusUpdate 更新显示消息
- MUST: `StatusBarWidget` impl `ratatui::widgets::Widget`
- MUST NOT: 引入本 spec 未列出的外部依赖
- 只修改以下文件: `crates/scode-tui/src/status_bar.rs`, `crates/scode-tui/src/app.rs`, `crates/scode-tui/src/layout.rs`, `crates/scode-tui/src/lib.rs`

## 前置知识

21-TUI-布局框架 产出了 `App`、`AppMode`、`ui()` 函数和占位状态栏：

```rust
// crates/scode-tui/src/app.rs
#[derive(Debug)]
pub struct App {
    pub mode: AppMode,
    pub running: bool,
}
```

```rust
// crates/scode-tui/src/layout.rs
fn render_status_bar(app: &App) -> Paragraph<'static> {
    let mode_str = match app.mode {
        AppMode::Normal => " NORMAL ",
        AppMode::Settings => " SETTINGS ",
        AppMode::Help => " HELP ",
    };
    Paragraph::new(mode_str)
        .style(Style::default().fg(Color::White).bg(Color::DarkGray))
}
```

08-消息总线 产出了 `BusEvent`，包含本 spec 需要的事件：

```rust
pub enum BusEvent {
    StatusUpdate { message: String },
    RetryProgress { attempt: u32, max: u32 },
    ModelChanged { model_id: String },
    // ...其他变体
}
```

05-i18n框架 产出了 `t!` 宏（本 spec 状态栏文本暂不做 i18n，固定英文，但翻译键预留）。

## 文件清单

| 文件路径 | 操作 | 说明 |
|---------|------|------|
| `crates/scode-tui/src/status_bar.rs` | 新建 | StatusBarState、StatusIndicator、StatusBarWidget、format_token_count |
| `crates/scode-tui/src/app.rs` | 修改 | App 添加 `pub status_bar: StatusBarState` 字段 |
| `crates/scode-tui/src/layout.rs` | 修改 | `render_status_bar` 替换为使用 StatusBarWidget |
| `crates/scode-tui/src/lib.rs` | 修改 | 添加 `pub mod status_bar;` |

## 数据结构

```rust
// crates/scode-tui/src/status_bar.rs

use std::fmt;

// ──────────────────────────────────────────
// 版本常量
// ──────────────────────────────────────────

/// 编译时从环境变量读取的版本号
///
/// 由 build.rs 或 Cargo.toml [package] version 通过
/// `SCODE_VERSION` 环境变量注入。
const VERSION: &str = env!("SCODE_VERSION");

// ──────────────────────────────────────────
// 状态指示器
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

// ──────────────────────────────────────────
// 状态栏状态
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
}

impl Default for StatusBarState {
    fn default() -> Self {
        Self::new()
    }
}
```

## 函数签名

```rust
// crates/scode-tui/src/status_bar.rs

use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style},
    text::{Line, Span},
    widgets::Widget,
};

// ──────────────────────────────────────────
// Token 格式化
// ──────────────────────────────────────────

/// 格式化 token 数量为人类可读字符串
///
/// 规则：
/// - count < 1000 → 原样输出，如 "42"
/// - 1000 <= count < 1_000_000 → 保留一位小数 + "k"，如 "1.2k"
/// - count >= 1_000_000 → 保留一位小数 + "M"，如 "1.2M"
///
/// # Examples
/// ```
/// assert_eq!(format_token_count(0), "0");
/// assert_eq!(format_token_count(999), "999");
/// assert_eq!(format_token_count(1000), "1.0k");
/// assert_eq!(format_token_count(1500), "1.5k");
/// assert_eq!(format_token_count(1_000_000), "1.0M");
/// ```
pub fn format_token_count(count: usize) -> String;

// ──────────────────────────────────────────
// Widget
// ──────────────────────────────────────────

/// 状态栏 Widget
///
/// 渲染为单行：左侧显示 version + model，右侧显示 tokens + status。
/// 各段之间以 `│` 分隔。
pub struct StatusBarWidget<'a> {
    state: &'a StatusBarState,
}

impl<'a> StatusBarWidget<'a> {
    /// 从状态引用创建 Widget
    pub fn new(state: &'a StatusBarState) -> Self;
}

impl<'a> Widget for StatusBarWidget<'a> {
    /// 将状态栏渲染到指定区域
    fn render(self, area: Rect, buf: &mut Buffer);
}

// ──────────────────────────────────────────
// BusEvent 处理
// ──────────────────────────────────────────

impl StatusBarState {
    /// 根据 BusEvent 更新状态栏
    ///
    /// 支持的事件：
    /// - RetryProgress → 设置 Retrying 状态
    /// - StatusUpdate → 根据 message 内容更新（"ready" → Ready, "thinking" → Thinking, 其他 → Error）
    /// - ModelChanged → 更新 model_name
    pub fn handle_bus_event(&mut self, event: &scode_core::bus::BusEvent);
}
```

## 实现步骤

### 步骤 1: 新建 status_bar.rs

- 文件: `crates/scode-tui/src/status_bar.rs`
- 操作: 新建

```rust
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

        let left_width: u16 = left_line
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
```

### 步骤 2: 修改 app.rs，添加 StatusBarState 字段

- 文件: `crates/scode-tui/src/app.rs`
- 操作: 修改

在 `App` 结构体中添加 `status_bar` 字段：

```rust
// crates/scode-tui/src/app.rs（修改部分）

use crate::status_bar::StatusBarState;

#[derive(Debug)]
pub struct App {
    /// 当前模式
    pub mode: AppMode,
    /// 是否仍在运行（设为 false 退出事件循环）
    pub running: bool,
    /// 状态栏状态
    pub status_bar: StatusBarState,
}

impl App {
    pub fn new() -> Self {
        Self {
            mode: AppMode::Normal,
            running: true,
            status_bar: StatusBarState::new(),
        }
    }

    // quit() 和 switch_mode() 保持不变
}
```

### 步骤 3: 修改 layout.rs，替换状态栏占位

- 文件: `crates/scode-tui/src/layout.rs`
- 操作: 修改

将 `render_status_bar` 函数替换为使用 `StatusBarWidget`：

```rust
// crates/scode-tui/src/layout.rs（修改部分）

use crate::status_bar::StatusBarWidget;

// 在 ui() 函数中，替换状态栏渲染：
// 原来:
//   let status_bar = render_status_bar(app);
//   frame.render_widget(status_bar, chunks[0]);
// 替换为:
    let status_bar = StatusBarWidget::new(&app.status_bar);
    frame.render_widget(status_bar, chunks[0]);

// 删除旧的 render_status_bar 函数
```

### 步骤 4: 修改 lib.rs，导出模块

- 文件: `crates/scode-tui/src/lib.rs`
- 操作: 修改

```rust
// crates/scode-tui/src/lib.rs（新增行）

pub mod status_bar;
```

## 测试用例

| 测试函数 | 验证内容 |
|---------|---------|
| `test_format_token_count_zero` | 0 → "0" |
| `test_format_token_count_small` | 1, 42, 999 原样输出 |
| `test_format_token_count_thousands` | 1000 → "1.0k", 1500 → "1.5k" |
| `test_format_token_count_millions` | 1_000_000 → "1.0M", 1_200_000 → "1.2M" |
| `test_format_token_count_boundary_999` | 999 → "999"（不进入 k 范围）|
| `test_format_token_count_boundary_1000` | 1000 → "1.0k"（边界进入 k）|
| `test_format_token_count_boundary_999999` | 999_999 → "1000.0k"（仍在 k 范围）|
| `test_format_token_count_boundary_1000000` | 1_000_000 → "1.0M"（边界进入 M）|
| `test_status_indicator_display_*` | 4 种状态的 Display 文本 |
| `test_status_color_*` | 4 种状态对应的颜色 |
| `test_status_bar_state_default` | 默认值：model="none", count=0, Ready |
| `test_handle_retry_progress` | RetryProgress → Retrying 状态 |
| `test_handle_status_update_ready` | StatusUpdate("ready") → Ready |
| `test_handle_status_update_thinking` | StatusUpdate("thinking") → Thinking |
| `test_handle_status_update_error` | StatusUpdate(other) → Error(other) |
| `test_handle_model_changed` | ModelChanged → 更新 model_name |
| `test_handle_unrelated_event_ignored` | Shutdown 等无关事件不改变状态 |
| `test_widget_renders_without_panic` | 80 列渲染不 panic |
| `test_widget_renders_with_all_status_variants` | 4 种状态 120 列渲染不 panic |
| `test_widget_narrow_terminal_no_panic` | 10 列极窄终端不 panic |

## 验收标准
1. `cargo test -p scode-tui` 全部通过
2. `cargo clippy -p scode-tui -- -D warnings` 无警告
3. `format_token_count` 所有边界值断言通过
4. 4 种 StatusIndicator 状态均能正确渲染、颜色正确
5. BusEvent 事件能正确更新 StatusBarState
6. 极窄终端（10 列）不 panic

## 边界与异常
- **极窄终端**: 当终端宽度不足以显示完整状态栏时，右侧部分不渲染（避免与左侧重叠），不 panic
- **空模型名**: model_name 为空字符串时正常渲染，不 panic
- **超大 token 数**: usize::MAX 时 format_token_count 输出 M 级别浮点字符串，不 panic
- **Error 消息过长**: 截断由终端宽度自然限制，不做主动截断
- **env!("SCODE_VERSION") 缺失**: 编译时报错，这是预期行为（需要 build.rs 或 Cargo.toml 配置）

// crates/scode-tui/src/layout.rs

use ratatui::{
    Frame,
    layout::{Constraint, Layout},
    style::{Color, Style},
    widgets::{Block, Borders, Paragraph},
};

use crate::app::{App, AppMode};

// ──────────────────────────────────────────
// 布局常量
// ──────────────────────────────────────────

/// 状态栏高度（行数）
const STATUS_BAR_HEIGHT: u16 = 1;

/// 输入区高度（行数，含边框）
const INPUT_AREA_HEIGHT: u16 = 3;

// ──────────────────────────────────────────
// 主绘制函数
// ──────────────────────────────────────────

/// 绘制主界面布局：状态栏 + 消息流 + 输入区。
///
/// 使用 `Layout::vertical` 将终端区域划分为三部分：
/// - 状态栏: 固定 1 行
/// - 消息流: 自适应剩余空间 (Min(0))
/// - 输入区: 固定 3 行
///
/// 各区域使用占位 Block/Paragraph，由后续 spec 替换为具体 Widget。
pub fn ui(frame: &mut Frame, app: &App) {
    let area = frame.area();

    // 三区域垂直布局
    let chunks = Layout::vertical([
        Constraint::Length(STATUS_BAR_HEIGHT),
        Constraint::Min(0),
        Constraint::Length(INPUT_AREA_HEIGHT),
    ])
    .split(area);

    // ── 状态栏 ──
    let status_bar = render_status_bar(app);
    frame.render_widget(status_bar, chunks[0]);

    // ── 消息流区域 ──
    let message_area = render_message_area(app);
    frame.render_widget(message_area, chunks[1]);

    // ── 输入区 ──
    let input_area = render_input_area(app);
    frame.render_widget(input_area, chunks[2]);
}

// ──────────────────────────────────────────
// 占位 Widget（后续 spec 替换）
// ──────────────────────────────────────────

/// 渲染状态栏（占位）
///
/// 显示当前模式名称。后续 spec 替换为完整状态栏组件。
fn render_status_bar(app: &App) -> Paragraph<'static> {
    let mode_str = match app.mode {
        AppMode::Normal => " NORMAL ",
        AppMode::Settings => " SETTINGS ",
        AppMode::Help => " HELP ",
    };

    Paragraph::new(mode_str)
        .style(Style::default().fg(Color::White).bg(Color::DarkGray))
}

/// 渲染消息流区域（占位）
///
/// 显示空的带边框区域。后续 spec 替换为消息列表组件。
fn render_message_area(_app: &App) -> Paragraph<'static> {
    Paragraph::new("")
        .block(
            Block::default()
                .borders(Borders::NONE)
                .title(" Messages "),
        )
}

/// 渲染输入区（占位）
///
/// 显示带边框的空输入区域。后续 spec 替换为文本编辑器组件。
fn render_input_area(_app: &App) -> Paragraph<'static> {
    Paragraph::new("")
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(" Input "),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    // ── 布局测试 ──

    #[test]
    fn test_ui_renders_without_panic() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        let app = App::new();

        terminal
            .draw(|frame| {
                ui(frame, &app);
            })
            .unwrap();
    }

    #[test]
    fn test_ui_renders_in_small_terminal() {
        // 最小终端：宽度 10，高度 5（1 状态栏 + 1 消息流 + 3 输入区）
        let backend = TestBackend::new(10, 5);
        let mut terminal = Terminal::new(backend).unwrap();
        let app = App::new();

        terminal
            .draw(|frame| {
                ui(frame, &app);
            })
            .unwrap();
    }

    #[test]
    fn test_ui_renders_in_large_terminal() {
        let backend = TestBackend::new(200, 60);
        let mut terminal = Terminal::new(backend).unwrap();
        let app = App::new();

        terminal
            .draw(|frame| {
                ui(frame, &app);
            })
            .unwrap();
    }

    #[test]
    fn test_ui_renders_all_modes() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();

        for mode in [AppMode::Normal, AppMode::Settings, AppMode::Help] {
            let mut app = App::new();
            app.switch_mode(mode);

            terminal
                .draw(|frame| {
                    ui(frame, &app);
                })
                .unwrap();
        }
    }

    // ── 占位组件测试 ──

    #[test]
    fn test_render_status_bar_normal() {
        let app = App::new();
        let widget = render_status_bar(&app);
        // 不 panic 即可，内容由后续 spec 完善
        let _ = widget;
    }

    #[test]
    fn test_render_message_area() {
        let app = App::new();
        let widget = render_message_area(&app);
        let _ = widget;
    }

    #[test]
    fn test_render_input_area() {
        let app = App::new();
        let widget = render_input_area(&app);
        let _ = widget;
    }

    // ── 布局常量测试 ──

    #[test]
    fn test_layout_constants() {
        assert_eq!(STATUS_BAR_HEIGHT, 1);
        assert_eq!(INPUT_AREA_HEIGHT, 3);
    }
}

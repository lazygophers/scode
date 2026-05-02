# 21-TUI 布局框架

## 元信息
- 依赖: [01-项目脚手架, 02-错误与日志, 03-配置模型, 04-配置加载, 05-i18n框架, 06-插件trait, 07-插件注册表, 08-消息总线, 20-RenderedLine]
- 产出:
  - `Cargo.toml`（修改，workspace.dependencies 添加 ratatui、crossterm）
  - `crates/scode-tui/Cargo.toml`（修改）
  - `crates/scode-tui/src/app.rs`（新建）
  - `crates/scode-tui/src/layout.rs`（新建）
  - `crates/scode-tui/src/event.rs`（新建）
  - `crates/scode-tui/src/terminal.rs`（新建）
  - `crates/scode-tui/src/lib.rs`（修改）
- 预计代码行数: ~550
- 验收命令: `cargo test -p scode-tui`

## 目标
实现 Ratatui 的基础 TUI 布局框架：三区域布局（状态栏、消息流、输入区）、async 事件循环、应用状态管理、终端初始化/恢复（含 panic 保护）。为后续 spec 提供 TUI 骨架。

## 约束
- MUST: 使用 `ratatui::layout::Layout::vertical` 划分三区域
- MUST: 状态栏固定 1 行，输入区固定 3 行（含边框），消息流区域自适应剩余空间
- MUST: 事件循环使用 crossterm 的 `EventStream`（async，基于 tokio）
- MUST: `setup_terminal` / `restore_terminal` 处理 panic（使用 `std::panic::set_hook` 在 panic 时恢复终端）
- MUST: `App` 和 `AppMode` 满足 `Debug`
- MUST: 各区域使用空 Widget 占位（后续 spec 填充具体组件）
- MUST: `Ctrl+C` 和 `q`（Normal 模式下）可退出应用
- MUST: 所有公开方法的错误统一使用 `scode_core::Result<T>`
- MUST NOT: 不包含具体的状态栏内容、消息渲染、输入编辑逻辑（后续 spec）
- MUST NOT: 不引入本 spec 未列出的外部依赖
- 只修改以下文件: `Cargo.toml`, `crates/scode-tui/Cargo.toml`, `crates/scode-tui/src/app.rs`, `crates/scode-tui/src/layout.rs`, `crates/scode-tui/src/event.rs`, `crates/scode-tui/src/terminal.rs`, `crates/scode-tui/src/lib.rs`

## 前置知识

02-错误与日志 产出了 `ScodeError` 和 `Result<T>`:

```rust
#[derive(Debug, Error)]
pub enum ScodeError {
    #[error("io error: {message} (path: {path:?})")]
    IoError {
        message: String,
        path: Option<PathBuf>,
        #[source]
        source: Option<std::io::Error>,
    },
    // ...其他变体
}

pub type Result<T> = std::result::Result<T, ScodeError>;
```

08-消息总线 产出了 `MessageBus`:

```rust
pub struct MessageBus { /* ... */ }

impl MessageBus {
    pub fn with_default_capacity() -> Self;
    pub fn publish(&self, event: BusEvent) -> usize;
    pub fn subscribe(&self) -> BusReceiver;
}
```

01-项目脚手架 产出了 `crates/scode-tui/`，当前结构：

```
scode/
├── Cargo.toml                       # workspace 根
├── crates/
│   └── scode-tui/
│       ├── Cargo.toml
│       └── src/
│           └── lib.rs               # 空的 lib 入口
```

### 布局示意

```
┌──────────────────────────────────────────────┐
│ 状态栏 (1行固定高度)                          │
├──────────────────────────────────────────────┤
│                                              │
│ 消息流区域 (自适应高度, 占剩余空间)            │
│                                              │
├──────────────────────────────────────────────┤
│ 输入区 (3行固定高度，含边框)                   │
└──────────────────────────────────────────────┘
```

## 文件清单

| 文件路径 | 操作 | 说明 |
|---------|------|------|
| `Cargo.toml` | 修改 | `[workspace.dependencies]` 添加 `ratatui = "0.29"`, `crossterm = { version = "0.28", features = ["event-stream"] }` |
| `crates/scode-tui/Cargo.toml` | 修改 | 添加 ratatui, crossterm, scode-core, tokio, futures 依赖 |
| `crates/scode-tui/src/app.rs` | 新建 | `AppMode` 枚举、`App` 状态结构 |
| `crates/scode-tui/src/layout.rs` | 新建 | 三区域布局函数 `ui()` |
| `crates/scode-tui/src/event.rs` | 新建 | 事件循环 `run_app()` 和按键处理 |
| `crates/scode-tui/src/terminal.rs` | 新建 | `setup_terminal()` / `restore_terminal()` / panic hook |
| `crates/scode-tui/src/lib.rs` | 修改 | 导出所有子模块 |

## 数据结构

```rust
// crates/scode-tui/src/app.rs

// ──────────────────────────────────────────
// 应用模式
// ──────────────────────────────────────────

/// TUI 应用的当前模式
///
/// 决定按键绑定行为和布局切换。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    /// 正常对话模式：消息流 + 输入区
    Normal,
    /// 设置页面
    Settings,
    /// 帮助页面
    Help,
}

impl Default for AppMode {
    fn default() -> Self {
        Self::Normal
    }
}

// ──────────────────────────────────────────
// 应用状态
// ──────────────────────────────────────────

/// TUI 应用的顶层状态
///
/// 持有当前模式和运行标志。
/// 各组件的具体状态（输入缓冲区、消息列表等）由后续 spec 添加字段。
#[derive(Debug)]
pub struct App {
    /// 当前模式
    pub mode: AppMode,
    /// 是否仍在运行（设为 false 退出事件循环）
    pub running: bool,
}

impl App {
    /// 创建默认应用状态
    pub fn new() -> Self {
        Self {
            mode: AppMode::Normal,
            running: true,
        }
    }

    /// 请求退出应用
    pub fn quit(&mut self) {
        self.running = false;
    }

    /// 切换到指定模式
    pub fn switch_mode(&mut self, mode: AppMode) {
        self.mode = mode;
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}
```

## 函数签名

```rust
// crates/scode-tui/src/terminal.rs

use std::io::Stdout;
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use scode_core::Result;

/// 初始化终端：进入 raw mode、启用备用屏幕、隐藏光标。
///
/// 同时设置 panic hook，确保 panic 时恢复终端状态。
pub fn setup_terminal() -> Result<Terminal<CrosstermBackend<Stdout>>>;

/// 恢复终端：退出 raw mode、关闭备用屏幕、显示光标。
pub fn restore_terminal(terminal: &mut Terminal<CrosstermBackend<Stdout>>) -> Result<()>;

/// 安装 panic hook，在 panic 时自动恢复终端。
///
/// 内部调用 `restore_terminal` 的逻辑，然后调用默认 panic handler。
fn install_panic_hook();
```

```rust
// crates/scode-tui/src/layout.rs

use ratatui::Frame;
use crate::app::App;

/// 绘制主界面布局：状态栏 + 消息流 + 输入区。
///
/// 使用 `Layout::vertical` 将终端区域划分为三部分：
/// - 状态栏: 固定 1 行
/// - 消息流: 自适应剩余空间 (Min(0))
/// - 输入区: 固定 3 行
///
/// 各区域使用空 Block 占位，由后续 spec 替换为具体 Widget。
pub fn ui(frame: &mut Frame, app: &App);
```

```rust
// crates/scode-tui/src/event.rs

use std::io::Stdout;
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use crossterm::event::KeyEvent;
use scode_core::Result;
use crate::app::App;

/// 运行 async 事件循环。
///
/// 循环：绘制 UI → 等待事件 → 处理事件 → 检查退出标志。
/// 使用 crossterm 的 `EventStream` 进行异步事件轮询。
pub async fn run_app(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    app: &mut App,
) -> Result<()>;

/// 处理按键事件。
///
/// Normal 模式下：
/// - `Ctrl+C` → 退出
/// - `q` → 退出
/// - `?` → 切换到 Help 模式
///
/// Help / Settings 模式下：
/// - `Esc` → 返回 Normal 模式
/// - `Ctrl+C` → 退出
fn handle_key(app: &mut App, key: KeyEvent);
```

## 实现步骤

### 步骤 1: 修改 workspace Cargo.toml 添加依赖

- 文件: `Cargo.toml`（workspace 根）
- 操作: 在 `[workspace.dependencies]` 中添加

```toml
ratatui = "0.29"
crossterm = { version = "0.28", features = ["event-stream"] }
```

### 步骤 2: 修改 crates/scode-tui/Cargo.toml

- 文件: `crates/scode-tui/Cargo.toml`
- 操作: 设置依赖

```toml
[package]
name = "scode-tui"
version.workspace = true
edition.workspace = true

[dependencies]
scode-core.workspace = true
ratatui.workspace = true
crossterm.workspace = true
tokio = { workspace = true, features = ["macros", "rt"] }
futures = "0.3"
tracing.workspace = true
```

### 步骤 3: 新建 app.rs

- 文件: `crates/scode-tui/src/app.rs`
- 操作: 新建

```rust
// crates/scode-tui/src/app.rs

// ──────────────────────────────────────────
// 应用模式
// ──────────────────────────────────────────

/// TUI 应用的当前模式
///
/// 决定按键绑定行为和布局切换。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    /// 正常对话模式：消息流 + 输入区
    Normal,
    /// 设置页面
    Settings,
    /// 帮助页面
    Help,
}

impl Default for AppMode {
    fn default() -> Self {
        Self::Normal
    }
}

// ──────────────────────────────────────────
// 应用状态
// ──────────────────────────────────────────

/// TUI 应用的顶层状态
///
/// 持有当前模式和运行标志。
/// 各组件的具体状态（输入缓冲区、消息列表等）由后续 spec 添加字段。
#[derive(Debug)]
pub struct App {
    /// 当前模式
    pub mode: AppMode,
    /// 是否仍在运行（设为 false 退出事件循环）
    pub running: bool,
}

impl App {
    /// 创建默认应用状态
    pub fn new() -> Self {
        Self {
            mode: AppMode::Normal,
            running: true,
        }
    }

    /// 请求退出应用
    pub fn quit(&mut self) {
        self.running = false;
    }

    /// 切换到指定模式
    pub fn switch_mode(&mut self, mode: AppMode) {
        self.mode = mode;
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_app_default() {
        let app = App::new();
        assert_eq!(app.mode, AppMode::Normal);
        assert!(app.running);
    }

    #[test]
    fn test_app_quit() {
        let mut app = App::new();
        assert!(app.running);
        app.quit();
        assert!(!app.running);
    }

    #[test]
    fn test_app_switch_mode() {
        let mut app = App::new();
        assert_eq!(app.mode, AppMode::Normal);

        app.switch_mode(AppMode::Help);
        assert_eq!(app.mode, AppMode::Help);

        app.switch_mode(AppMode::Settings);
        assert_eq!(app.mode, AppMode::Settings);

        app.switch_mode(AppMode::Normal);
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn test_app_mode_default() {
        let mode = AppMode::default();
        assert_eq!(mode, AppMode::Normal);
    }

    #[test]
    fn test_app_debug() {
        let app = App::new();
        let debug_str = format!("{:?}", app);
        assert!(debug_str.contains("App"));
        assert!(debug_str.contains("Normal"));
    }

    #[test]
    fn test_app_mode_clone() {
        let mode = AppMode::Settings;
        let cloned = mode;
        assert_eq!(mode, cloned);
    }

    #[test]
    fn test_app_mode_eq() {
        assert_eq!(AppMode::Normal, AppMode::Normal);
        assert_ne!(AppMode::Normal, AppMode::Help);
        assert_ne!(AppMode::Help, AppMode::Settings);
    }
}
```

### 步骤 4: 新建 terminal.rs

- 文件: `crates/scode-tui/src/terminal.rs`
- 操作: 新建

```rust
// crates/scode-tui/src/terminal.rs

use std::io::{self, Stdout};

use crossterm::{
    execute,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
    cursor,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use tracing::error;

use scode_core::Result;
use scode_core::ScodeError;

// ──────────────────────────────────────────
// Panic hook
// ──────────────────────────────────────────

/// 安装 panic hook，在 panic 时自动恢复终端。
///
/// 保存默认 panic handler，在其之前执行终端恢复逻辑。
/// 确保即使程序 panic，终端也不会被留在 raw mode。
fn install_panic_hook() {
    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        // 尝试恢复终端，忽略恢复过程中的错误
        let _ = terminal::disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, cursor::Show);
        // 调用原始 panic handler 打印 panic 信息
        original_hook(panic_info);
    }));
}

// ──────────────────────────────────────────
// 终端初始化 / 恢复
// ──────────────────────────────────────────

/// 初始化终端：进入 raw mode、启用备用屏幕、隐藏光标。
///
/// 同时安装 panic hook，确保 panic 时恢复终端状态。
///
/// # Errors
/// 如果终端初始化失败（raw mode、备用屏幕），返回 `ScodeError::IoError`。
pub fn setup_terminal() -> Result<Terminal<CrosstermBackend<Stdout>>> {
    // 先安装 panic hook
    install_panic_hook();

    // 启用 raw mode
    terminal::enable_raw_mode().map_err(|e| ScodeError::IoError {
        message: "failed to enable raw mode".to_string(),
        path: None,
        source: Some(e),
    })?;

    // 进入备用屏幕 + 隐藏光标
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, cursor::Hide).map_err(|e| ScodeError::IoError {
        message: "failed to enter alternate screen".to_string(),
        path: None,
        source: Some(e),
    })?;

    // 创建 ratatui Terminal
    let backend = CrosstermBackend::new(stdout);
    let terminal = Terminal::new(backend).map_err(|e| ScodeError::IoError {
        message: "failed to create terminal".to_string(),
        path: None,
        source: Some(e),
    })?;

    Ok(terminal)
}

/// 恢复终端：退出 raw mode、关闭备用屏幕、显示光标。
///
/// 应在应用退出时调用，或在错误恢复路径中调用。
///
/// # Errors
/// 如果终端恢复失败，返回 `ScodeError::IoError`。
pub fn restore_terminal(terminal: &mut Terminal<CrosstermBackend<Stdout>>) -> Result<()> {
    terminal::disable_raw_mode().map_err(|e| ScodeError::IoError {
        message: "failed to disable raw mode".to_string(),
        path: None,
        source: Some(e),
    })?;

    execute!(terminal.backend_mut(), LeaveAlternateScreen, cursor::Show).map_err(|e| {
        ScodeError::IoError {
            message: "failed to leave alternate screen".to_string(),
            path: None,
            source: Some(e),
        }
    })?;

    terminal.show_cursor().map_err(|e| ScodeError::IoError {
        message: "failed to show cursor".to_string(),
        path: None,
        source: Some(e),
    })?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // 注意: setup_terminal / restore_terminal 是终端 I/O 操作，
    // 在 CI 环境中无法真正测试。
    // 以下测试仅验证 panic hook 安装不会 panic。

    #[test]
    fn test_install_panic_hook_does_not_panic() {
        // 调用 install_panic_hook 不应 panic
        install_panic_hook();
    }
}
```

### 步骤 5: 新建 layout.rs

- 文件: `crates/scode-tui/src/layout.rs`
- 操作: 新建

```rust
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
```

### 步骤 6: 新建 event.rs

- 文件: `crates/scode-tui/src/event.rs`
- 操作: 新建

```rust
// crates/scode-tui/src/event.rs

use std::io::Stdout;

use crossterm::event::{Event, EventStream, KeyCode, KeyEvent, KeyModifiers};
use futures::StreamExt;
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use tracing::{debug, trace};

use scode_core::Result;
use scode_core::ScodeError;

use crate::app::{App, AppMode};
use crate::layout::ui;

// ──────────────────────────────────────────
// 事件循环
// ──────────────────────────────────────────

/// 运行 async 事件循环。
///
/// 循环：绘制 UI → 等待事件 → 处理事件 → 检查退出标志。
/// 使用 crossterm 的 `EventStream` 进行异步事件轮询。
///
/// # Errors
/// 如果绘制或事件读取失败，返回 `ScodeError::IoError`。
pub async fn run_app(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    app: &mut App,
) -> Result<()> {
    let mut event_stream = EventStream::new();

    loop {
        // 绘制 UI
        terminal.draw(|frame| ui(frame, app)).map_err(|e| {
            ScodeError::IoError {
                message: "failed to draw terminal frame".to_string(),
                path: None,
                source: Some(e),
            }
        })?;

        // 等待下一个事件
        let event = event_stream.next().await;

        match event {
            Some(Ok(Event::Key(key))) => {
                trace!(?key, "key event received");
                handle_key(app, key);
            }
            Some(Ok(Event::Resize(width, height))) => {
                debug!(width, height, "terminal resized");
                // ratatui 在下一次 draw 时自动处理 resize，无需额外操作
            }
            Some(Ok(_)) => {
                // 忽略 Mouse、Focus、Paste 等事件
            }
            Some(Err(e)) => {
                return Err(ScodeError::IoError {
                    message: "failed to read terminal event".to_string(),
                    path: None,
                    source: Some(e),
                });
            }
            None => {
                // EventStream 结束（不太可能发生）
                debug!("event stream ended");
                app.quit();
            }
        }

        if !app.running {
            break;
        }
    }

    Ok(())
}

// ──────────────────────────────────────────
// 按键处理
// ──────────────────────────────────────────

/// 处理按键事件。
///
/// Normal 模式下：
/// - `Ctrl+C` → 退出
/// - `q` → 退出
/// - `?` → 切换到 Help 模式
///
/// Help / Settings 模式下：
/// - `Esc` → 返回 Normal 模式
/// - `Ctrl+C` → 退出
fn handle_key(app: &mut App, key: KeyEvent) {
    // Ctrl+C 在所有模式下退出
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        debug!("Ctrl+C pressed, quitting");
        app.quit();
        return;
    }

    match app.mode {
        AppMode::Normal => match key.code {
            KeyCode::Char('q') => {
                debug!("'q' pressed in Normal mode, quitting");
                app.quit();
            }
            KeyCode::Char('?') => {
                debug!("'?' pressed, switching to Help mode");
                app.switch_mode(AppMode::Help);
            }
            _ => {
                // 其他按键由后续 spec 处理（输入编辑等）
            }
        },
        AppMode::Help | AppMode::Settings => match key.code {
            KeyCode::Esc => {
                debug!("Esc pressed, returning to Normal mode");
                app.switch_mode(AppMode::Normal);
            }
            _ => {
                // 其他按键由后续 spec 处理
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};

    /// 创建一个按键事件（简写）
    fn key_event(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent {
            code,
            modifiers,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        }
    }

    // ── Normal 模式按键测试 ──

    #[test]
    fn test_ctrl_c_quits_in_normal_mode() {
        let mut app = App::new();
        assert!(app.running);

        handle_key(&mut app, key_event(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(!app.running);
    }

    #[test]
    fn test_q_quits_in_normal_mode() {
        let mut app = App::new();
        assert!(app.running);

        handle_key(&mut app, key_event(KeyCode::Char('q'), KeyModifiers::NONE));
        assert!(!app.running);
    }

    #[test]
    fn test_question_mark_switches_to_help() {
        let mut app = App::new();
        assert_eq!(app.mode, AppMode::Normal);

        handle_key(&mut app, key_event(KeyCode::Char('?'), KeyModifiers::NONE));
        assert_eq!(app.mode, AppMode::Help);
        assert!(app.running);
    }

    #[test]
    fn test_other_keys_do_nothing_in_normal_mode() {
        let mut app = App::new();

        handle_key(&mut app, key_event(KeyCode::Char('a'), KeyModifiers::NONE));
        assert_eq!(app.mode, AppMode::Normal);
        assert!(app.running);
    }

    // ── Help 模式按键测试 ──

    #[test]
    fn test_esc_returns_to_normal_from_help() {
        let mut app = App::new();
        app.switch_mode(AppMode::Help);

        handle_key(&mut app, key_event(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn test_ctrl_c_quits_in_help_mode() {
        let mut app = App::new();
        app.switch_mode(AppMode::Help);

        handle_key(&mut app, key_event(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(!app.running);
    }

    // ── Settings 模式按键测试 ──

    #[test]
    fn test_esc_returns_to_normal_from_settings() {
        let mut app = App::new();
        app.switch_mode(AppMode::Settings);

        handle_key(&mut app, key_event(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn test_ctrl_c_quits_in_settings_mode() {
        let mut app = App::new();
        app.switch_mode(AppMode::Settings);

        handle_key(&mut app, key_event(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert!(!app.running);
    }

    // ── q 不在非 Normal 模式下退出 ──

    #[test]
    fn test_q_does_not_quit_in_help_mode() {
        let mut app = App::new();
        app.switch_mode(AppMode::Help);

        handle_key(&mut app, key_event(KeyCode::Char('q'), KeyModifiers::NONE));
        assert!(app.running);
        assert_eq!(app.mode, AppMode::Help);
    }
}
```

### 步骤 7: 修改 lib.rs 导出模块

- 文件: `crates/scode-tui/src/lib.rs`
- 操作: 替换为以下内容

```rust
// crates/scode-tui/src/lib.rs

pub mod app;
pub mod event;
pub mod layout;
pub mod terminal;

pub use app::{App, AppMode};
pub use event::run_app;
pub use terminal::{restore_terminal, setup_terminal};
```

- 预期结果: `cargo check -p scode-tui` 通过

## 测试用例

测试代码已内嵌在各步骤的 `#[cfg(test)] mod tests` 中。运行：

```bash
cargo test -p scode-tui

# 预期输出（18 个测试全部通过）：
# test app::tests::test_app_debug ... ok
# test app::tests::test_app_default ... ok
# test app::tests::test_app_mode_clone ... ok
# test app::tests::test_app_mode_default ... ok
# test app::tests::test_app_mode_eq ... ok
# test app::tests::test_app_quit ... ok
# test app::tests::test_app_switch_mode ... ok
# test event::tests::test_ctrl_c_quits_in_help_mode ... ok
# test event::tests::test_ctrl_c_quits_in_normal_mode ... ok
# test event::tests::test_ctrl_c_quits_in_settings_mode ... ok
# test event::tests::test_esc_returns_to_normal_from_help ... ok
# test event::tests::test_esc_returns_to_normal_from_settings ... ok
# test event::tests::test_other_keys_do_nothing_in_normal_mode ... ok
# test event::tests::test_q_does_not_quit_in_help_mode ... ok
# test event::tests::test_q_quits_in_normal_mode ... ok
# test event::tests::test_question_mark_switches_to_help ... ok
# test layout::tests::test_layout_constants ... ok
# test layout::tests::test_render_input_area ... ok
# test layout::tests::test_render_message_area ... ok
# test layout::tests::test_render_status_bar_normal ... ok
# test layout::tests::test_ui_renders_all_modes ... ok
# test layout::tests::test_ui_renders_in_large_terminal ... ok
# test layout::tests::test_ui_renders_in_small_terminal ... ok
# test layout::tests::test_ui_renders_without_panic ... ok
# test terminal::tests::test_install_panic_hook_does_not_panic ... ok
#
# test result: ok. 25 passed; 0 failed; 0 ignored
```

## 验收标准

```bash
# 1. 编译通过
cargo check -p scode-tui

# 2. 所有测试通过
cargo test -p scode-tui
# test result: ok. 25 passed; 0 failed; 0 ignored

# 3. Clippy 无警告
cargo clippy -p scode-tui -- -D warnings

# 4. 布局三区域高度正确
# test_ui_renders_without_panic 和 test_ui_renders_in_small_terminal 通过即可
```

## 边界与异常

| 场景 | 处理方式 |
|------|----------|
| 终端高度 < 5 行 | `Layout::vertical` 自动压缩消息流区域至 0 行，不 panic |
| 终端宽度 < 10 列 | ratatui 自动截断内容，不 panic |
| 初始化 raw mode 失败 | `setup_terminal` 返回 `ScodeError::IoError` |
| 应用 panic | panic hook 恢复终端后打印 panic 信息 |
| EventStream 结束 | 设置 `app.running = false` 退出循环 |
| 事件读取错误 | 返回 `ScodeError::IoError`，由调用方恢复终端后退出 |
| CI 环境无终端 | `setup_terminal` 会失败，调用方应在有 TTY 时才调用；单元测试使用 `TestBackend` 不需要真终端 |
| 多次调用 `install_panic_hook` | 安全，每次覆盖前一个 hook |
| Resize 事件 | ratatui 在下一次 `draw` 时自动获取新终端尺寸，无需手动处理 |

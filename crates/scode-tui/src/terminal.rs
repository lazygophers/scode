// crates/scode-tui/src/terminal.rs

use std::io::{self, Stdout};

use crossterm::{
    execute,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
    cursor,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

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

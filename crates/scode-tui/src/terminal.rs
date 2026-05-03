// crates/scode-tui/src/terminal.rs

use std::io::{self, Stdout};

use crossterm::{
    cursor, execute,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use scode_core::Result;
use scode_core::ScodeError;

#[cfg(test)]
use pty::fork::Fork;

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

    #[test]
    fn test_install_panic_hook_multiple_times() {
        // 多次安装panic hook应该是安全的
        install_panic_hook();
        install_panic_hook();
        install_panic_hook();
    }

    // 条件编译的PTY测试（需要显式启用integration-tests feature）
    #[test]
    #[cfg(feature = "integration-tests")]
    fn test_setup_and_restore_terminal_in_pty() {
        use pty::fork::Fork;

        // 尝试创建 PTY，如果失败则跳过测试（非交互式环境）
        let fork = match Fork::new(file!()) {
            Ok(f) => f,
            Err(_) => {
                // PTY 不可用，跳过测试
                return;
            }
        };

        if fork.is_child().is_ok() {
            // 子进程：测试终端操作
            match setup_terminal() {
                Ok(mut terminal) => {
                    // 终端初始化成功，休眠一小段时间
                    std::thread::sleep(std::time::Duration::from_millis(100));

                    // 测试恢复终端
                    let result = restore_terminal(&mut terminal);

                    if result.is_err() {
                        // 恢复失败，退出码1
                        std::process::exit(1);
                    }

                    // 成功，退出码0
                    std::process::exit(0);
                }
                Err(_) => {
                    // 终端初始化失败，退出码2
                    std::process::exit(2);
                }
            }
        } else {
            // 父进程：等待子进程完成
            let result = fork.wait();
            assert!(result.is_ok());
            let status = result.unwrap();
            // 在Unix上，exit code 0表示成功
            #[cfg(unix)]
            assert_eq!(status, 0);
        }
    }

    #[test]
    fn test_error_messages_are_descriptive() {
        // 测试错误消息的构造
        use std::path::PathBuf;
        let error = ScodeError::IoError {
            message: "test error".to_string(),
            path: Some(PathBuf::from("/test/path")),
            source: None,
        };

        assert!(error.to_string().contains("test error"));
    }

    #[test]
    fn test_terminal_size_struct() {
        // 测试终端大小相关结构体
        use ratatui::layout::Size;
        let size = Size::new(80, 24);
        assert_eq!(size.width, 80);
        assert_eq!(size.height, 24);
    }
}

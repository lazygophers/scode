// crates/scode-tui/src/event.rs

use std::io::Stdout;

use crossterm::event::{Event, EventStream, KeyCode, KeyEvent, KeyModifiers};
use futures::StreamExt;
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use tracing::{debug, trace};

use scode_core::Result;
use scode_core::ScodeError;
use scode_i18n::t;

use crate::app::{App, AppMode};
use crate::layout::ui;
use crate::settings::{handle_settings_key, SettingsAction};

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
        terminal
            .draw(|frame| ui(frame, app))
            .map_err(|e| ScodeError::IoError {
                message: "failed to draw terminal frame".to_string(),
                path: None,
                source: Some(e),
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
        AppMode::Settings => {
            if let Some(ref mut state) = app.settings_state {
                match handle_settings_key(state, key) {
                    SettingsAction::Continue => {}
                    SettingsAction::SaveAndExit => {
                        use scode_config::save_to_file;
                        let config = state.draft_config.clone();
                        let config_path = dirs::home_dir()
                            .unwrap_or_default()
                            .join(".scode")
                            .join("config.yaml");
                        match save_to_file(&config, &config_path) {
                            Ok(()) => {
                                app.exit_settings();
                            }
                            Err(e) => {
                                if let Some(ref mut s) = app.settings_state {
                                    s.status_message = Some(format!(
                                        "{}: {}",
                                        t!("settings.error.save_failed"),
                                        e
                                    ));
                                }
                            }
                        }
                    }
                    SettingsAction::CancelAndExit => {
                        app.exit_settings();
                    }
                }
            }
        }
        AppMode::Help => match key.code {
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

        handle_key(
            &mut app,
            key_event(KeyCode::Char('c'), KeyModifiers::CONTROL),
        );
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

        handle_key(
            &mut app,
            key_event(KeyCode::Char('c'), KeyModifiers::CONTROL),
        );
        assert!(!app.running);
    }

    // ── Settings 模式按键测试 ──

    #[test]
    fn test_esc_returns_to_normal_from_settings() {
        let _ = scode_i18n::I18n::init("zh-CN");
        let mut app = App::new();
        let config = scode_config::ScodeConfig::default();
        app.enter_settings(&config);

        assert_eq!(app.mode, AppMode::Settings);
        assert!(app.settings_state.is_some());

        handle_key(&mut app, key_event(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(app.mode, AppMode::Normal);
        assert!(app.settings_state.is_none());
    }

    #[test]
    fn test_ctrl_c_quits_in_settings_mode() {
        let _ = scode_i18n::I18n::init("zh-CN");
        let mut app = App::new();
        let config = scode_config::ScodeConfig::default();
        app.enter_settings(&config);

        handle_key(
            &mut app,
            key_event(KeyCode::Char('c'), KeyModifiers::CONTROL),
        );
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

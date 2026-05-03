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

    // ── 其他按键测试 ──

    #[test]
    fn test_ctrl_s_in_settings_mode_exits_settings() {
        let _ = scode_i18n::I18n::init("zh-CN");
        let mut app = App::new();
        let config = scode_config::ScodeConfig::default();
        app.enter_settings(&config);

        handle_key(
            &mut app,
            key_event(KeyCode::Char('s'), KeyModifiers::CONTROL),
        );

        // Ctrl+S 在设置模式下会保存并退出设置模式，但应用继续运行
        assert!(app.running);
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn test_up_arrow_in_normal_mode() {
        let mut app = App::new();
        handle_key(&mut app, key_event(KeyCode::Up, KeyModifiers::NONE));

        // 在 Normal 模式下，Up 键应该被忽略
        assert!(app.running);
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn test_down_arrow_in_normal_mode() {
        let mut app = App::new();
        handle_key(&mut app, key_event(KeyCode::Down, KeyModifiers::NONE));

        // 在 Normal 模式下，Down 键应该被忽略
        assert!(app.running);
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn test_left_arrow_in_normal_mode() {
        let mut app = App::new();
        handle_key(&mut app, key_event(KeyCode::Left, KeyModifiers::NONE));

        // 在 Normal 模式下，Left 键应该被忽略
        assert!(app.running);
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn test_right_arrow_in_normal_mode() {
        let mut app = App::new();
        handle_key(&mut app, key_event(KeyCode::Right, KeyModifiers::NONE));

        // 在 Normal 模式下，Right 键应该被忽略
        assert!(app.running);
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn test_tab_in_normal_mode() {
        let mut app = App::new();
        handle_key(&mut app, key_event(KeyCode::Tab, KeyModifiers::NONE));

        // 在 Normal 模式下，Tab 键应该被忽略
        assert!(app.running);
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn test_enter_in_normal_mode() {
        let mut app = App::new();
        handle_key(&mut app, key_event(KeyCode::Enter, KeyModifiers::NONE));

        // 在 Normal 模式下，Enter 键应该被忽略
        assert!(app.running);
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn test_backspace_in_normal_mode() {
        let mut app = App::new();
        handle_key(&mut app, key_event(KeyCode::Backspace, KeyModifiers::NONE));

        // 在 Normal 模式下，Backspace 键应该被忽略
        assert!(app.running);
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn test_f_keys_in_normal_mode() {
        let mut app = App::new();
        handle_key(&mut app, key_event(KeyCode::F(1), KeyModifiers::NONE));

        // 在 Normal 模式下，F1 键应该被忽略
        assert!(app.running);
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn test_page_up_in_normal_mode() {
        let mut app = App::new();
        handle_key(&mut app, key_event(KeyCode::PageUp, KeyModifiers::NONE));

        // 在 Normal 模式下，PageUp 键应该被忽略
        assert!(app.running);
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn test_page_down_in_normal_mode() {
        let mut app = App::new();
        handle_key(&mut app, key_event(KeyCode::PageDown, KeyModifiers::NONE));

        // 在 Normal 模式下，PageDown 键应该被忽略
        assert!(app.running);
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn test_home_in_normal_mode() {
        let mut app = App::new();
        handle_key(&mut app, key_event(KeyCode::Home, KeyModifiers::NONE));

        // 在 Normal 模式下，Home 键应该被忽略
        assert!(app.running);
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn test_end_in_normal_mode() {
        let mut app = App::new();
        handle_key(&mut app, key_event(KeyCode::End, KeyModifiers::NONE));

        // 在 Normal 模式下，End 键应该被忽略
        assert!(app.running);
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn test_delete_in_normal_mode() {
        let mut app = App::new();
        handle_key(&mut app, key_event(KeyCode::Delete, KeyModifiers::NONE));

        // 在 Normal 模式下，Delete 键应该被忽略
        assert!(app.running);
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn test_insert_in_normal_mode() {
        let mut app = App::new();
        handle_key(&mut app, key_event(KeyCode::Insert, KeyModifiers::NONE));

        // 在 Normal 模式下，Insert 键应该被忽略
        assert!(app.running);
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn test_null_in_normal_mode() {
        let mut app = App::new();
        handle_key(&mut app, key_event(KeyCode::Null, KeyModifiers::NONE));

        // 在 Normal 模式下，Null 键应该被忽略
        assert!(app.running);
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn test_ctrl_c_with_alt_modifier() {
        let mut app = App::new();
        // Ctrl+Alt+C 也应该退出（只要包含 CONTROL 修饰符）
        handle_key(
            &mut app,
            key_event(
                KeyCode::Char('c'),
                KeyModifiers::CONTROL | KeyModifiers::ALT,
            ),
        );
        assert!(!app.running);
    }

    #[test]
    fn test_ctrl_c_with_shift_modifier() {
        let mut app = App::new();
        // Ctrl+Shift+C 也应该退出
        handle_key(
            &mut app,
            key_event(
                KeyCode::Char('c'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT,
            ),
        );
        assert!(!app.running);
    }

    #[test]
    fn test_char_without_ctrl_does_not_quit() {
        let mut app = App::new();
        // 'c' 键没有 CONTROL 修饰符，不应该退出
        handle_key(&mut app, key_event(KeyCode::Char('c'), KeyModifiers::NONE));
        assert!(app.running);
    }

    #[test]
    fn test_modifier_key_alone() {
        let mut app = App::new();
        // 单独的修饰键应该被忽略（使用 ScrollLock 作为示例）
        handle_key(&mut app, key_event(KeyCode::ScrollLock, KeyModifiers::NONE));
        assert!(app.running);
    }

    #[test]
    fn test_multiple_quick_quit_attempts() {
        let mut app = App::new();
        // 多次退出尝试
        handle_key(&mut app, key_event(KeyCode::Char('q'), KeyModifiers::NONE));
        assert!(!app.running);
        // 再次调用不应该有问题
        handle_key(&mut app, key_event(KeyCode::Char('q'), KeyModifiers::NONE));
        assert!(!app.running);
    }

    #[test]
    fn test_mode_switching_sequence() {
        let mut app = App::new();

        // Normal -> Help
        handle_key(&mut app, key_event(KeyCode::Char('?'), KeyModifiers::NONE));
        assert_eq!(app.mode, AppMode::Help);

        // Help -> Normal
        handle_key(&mut app, key_event(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(app.mode, AppMode::Normal);

        // Normal -> Help again
        handle_key(&mut app, key_event(KeyCode::Char('?'), KeyModifiers::NONE));
        assert_eq!(app.mode, AppMode::Help);
    }

    #[test]
    fn test_unknown_key_codes() {
        // 测试一些不太常见的键码
        let key_codes = vec![KeyCode::KeypadBegin, KeyCode::ScrollLock];

        for key_code in key_codes {
            let mut app = App::new();
            handle_key(&mut app, key_event(key_code, KeyModifiers::NONE));
            assert!(app.running);
            assert_eq!(app.mode, AppMode::Normal);
        }
    }

    #[test]
    fn test_ctrl_c_in_all_modes() {
        // 测试Ctrl+C在所有模式下都退出
        let modes = vec![AppMode::Normal, AppMode::Help, AppMode::Settings];

        for mode in modes {
            let mut app = App::new();
            app.switch_mode(mode);

            handle_key(
                &mut app,
                key_event(KeyCode::Char('c'), KeyModifiers::CONTROL),
            );
            assert!(!app.running, "Ctrl+C should quit in {:?}", mode);
        }
    }

    #[test]
    fn test_char_case_sensitivity() {
        let mut app = App::new();
        // 大写Q不应该退出（只有小写q退出）
        handle_key(&mut app, key_event(KeyCode::Char('Q'), KeyModifiers::SHIFT));
        assert!(app.running);
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn test_number_keys_in_normal_mode() {
        // 数字键应该被忽略
        for n in 0..=9 {
            let mut app = App::new();
            handle_key(
                &mut app,
                key_event(KeyCode::Char((n + '0' as u8) as char), KeyModifiers::NONE),
            );
            assert!(app.running);
        }
    }

    #[test]
    fn test_ctrl_shift_c_exits() {
        let mut app = App::new();
        // Ctrl+Shift+C也应该退出（包含CONTROL修饰符）
        handle_key(
            &mut app,
            key_event(
                KeyCode::Char('c'),
                KeyModifiers::CONTROL | KeyModifiers::SHIFT,
            ),
        );
        assert!(!app.running);
    }

    #[test]
    fn test_ctrl_alt_c_exits() {
        let mut app = App::new();
        // Ctrl+Alt+C也应该退出
        handle_key(
            &mut app,
            key_event(
                KeyCode::Char('c'),
                KeyModifiers::CONTROL | KeyModifiers::ALT,
            ),
        );
        assert!(!app.running);
    }

    #[test]
    fn test_question_mark_with_shift() {
        let mut app = App::new();
        // Shift+?应该切换到Help模式
        handle_key(&mut app, key_event(KeyCode::Char('?'), KeyModifiers::SHIFT));
        assert_eq!(app.mode, AppMode::Help);
        assert!(app.running);
    }

    #[test]
    fn test_mode_transitions() {
        let mut app = App::new();

        // Normal -> Help
        handle_key(&mut app, key_event(KeyCode::Char('?'), KeyModifiers::NONE));
        assert_eq!(app.mode, AppMode::Help);

        // Help -> Normal
        handle_key(&mut app, key_event(KeyCode::Esc, KeyModifiers::NONE));
        assert_eq!(app.mode, AppMode::Normal);

        // Normal -> Help again
        handle_key(&mut app, key_event(KeyCode::Char('?'), KeyModifiers::NONE));
        assert_eq!(app.mode, AppMode::Help);
    }

    #[test]
    fn test_multiple_quit_attempts() {
        let mut app = App::new();

        // 第一次quit
        handle_key(&mut app, key_event(KeyCode::Char('q'), KeyModifiers::NONE));
        assert!(!app.running);

        // 后续的quit调用不应该有问题
        handle_key(&mut app, key_event(KeyCode::Char('q'), KeyModifiers::NONE));
        assert!(!app.running);
    }
}

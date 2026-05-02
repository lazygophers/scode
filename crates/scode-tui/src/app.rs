// crates/scode-tui/src/app.rs

use crate::input::InputState;
use crate::settings::SettingsState;
use crate::status_bar::StatusBarState;
use scode_config::ScodeConfig;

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
    /// 状态栏状态
    pub status_bar: StatusBarState,
    /// 输入区状态
    pub input: InputState,
    /// 设置页面状态，仅在 AppMode::Settings 时 Some
    pub settings_state: Option<SettingsState>,
}

impl App {
    /// 创建默认应用状态
    pub fn new() -> Self {
        Self {
            mode: AppMode::Normal,
            running: true,
            status_bar: StatusBarState::new(),
            input: InputState::new(),
            settings_state: None,
        }
    }

    /// 进入设置页面，从给定 config 创建 SettingsState
    pub fn enter_settings(&mut self, config: &ScodeConfig) {
        self.settings_state = Some(SettingsState::new(config));
        self.mode = AppMode::Settings;
    }

    /// 退出设置页面
    pub fn exit_settings(&mut self) {
        self.settings_state = None;
        self.mode = AppMode::Normal;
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

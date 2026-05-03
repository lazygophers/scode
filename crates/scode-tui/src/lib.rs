// crates/scode-tui/src/lib.rs

pub mod app;
pub mod event;
pub mod input;
pub mod layout;
pub mod message_flow;
pub mod scroll;
pub mod settings;
pub mod status_bar;
pub mod terminal;

pub use app::{App, AppMode};
pub use event::run_app;
pub use input::{InputState, InputWidget};
pub use message_flow::{MessageFlowState, MessageFlowWidget, RenderedMessage};
pub use scroll::{ScrollState, ScrollbarWidget};
pub use settings::{
    handle_settings_key, render_settings, SettingsAction, SettingsField, SettingsState,
};
pub use status_bar::{format_token_count, StatusBarState, StatusIndicator};
pub use terminal::{restore_terminal, setup_terminal};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_app_type_exists() {
        // 验证 App 类型可以正常使用
        let _ = App::new();
    }

    #[test]
    fn test_app_mode_enum() {
        // 验证 AppMode 枚举存在
        let mode = AppMode::Normal;
        assert!(matches!(mode, AppMode::Normal));
    }

    #[test]
    fn test_input_state_type() {
        // 验证 InputState 类型存在
        let _ = InputState::new();
    }

    #[test]
    fn test_scroll_state_type() {
        // 验证 ScrollState 类型存在
        let _ = ScrollState::new();
    }

    #[test]
    fn test_settings_state_type() {
        // 验证 SettingsState 类型存在
        use scode_config::ScodeConfig;
        let config = ScodeConfig::default();
        let _ = SettingsState::new(&config);
    }

    #[test]
    fn test_message_flow_state_type() {
        // 验证 MessageFlowState 类型存在
        let _ = MessageFlowState::new();
    }

    #[test]
    fn test_status_bar_state_type() {
        // 验证 StatusBarState 类型存在
        let _ = StatusBarState::new();
    }

    #[test]
    fn test_all_modules_are_public() {
        // 验证所有公共模块都可以访问
        // 这些只是类型验证，不创建实例
        let _: fn() -> App = App::new;
        let _: fn() -> InputState = InputState::new;
        let _: fn() -> ScrollState = ScrollState::new;
        let _: fn() -> MessageFlowState = MessageFlowState::new;
        let _: fn() -> StatusBarState = StatusBarState::new;
    }

    #[test]
    fn test_reexported_types_are_accessible() {
        // 验证重导出的类型可以正常使用
        let _ = App::new();
        let _ = AppMode::Normal;
        let _ = InputState::new();
        let _ = ScrollState::new();
        let _ = MessageFlowState::new();
        let _ = StatusBarState::new();
    }

    #[test]
    fn test_settings_action_enum() {
        // 验证 SettingsAction 枚举存在
        use crate::settings::SettingsAction;
        let action = SettingsAction::Continue;
        assert!(matches!(action, SettingsAction::Continue));
    }

    #[test]
    fn test_settings_field_enum() {
        // 验证 SettingsField 枚举存在
        use crate::settings::SettingsField;
        let field = SettingsField::Text {
            label: "test".to_string(),
            value: "value".to_string(),
            masked: false,
        };
        assert!(matches!(field, SettingsField::Text { .. }));
    }

    #[test]
    fn test_status_indicator_enum() {
        // 验证 StatusIndicator 枚举存在
        use crate::status_bar::StatusIndicator;
        let indicator = StatusIndicator::Ready;
        assert!(matches!(indicator, StatusIndicator::Ready));
    }

    #[test]
    fn test_format_token_count_function() {
        // 验证 format_token_count 函数存在
        let result = format_token_count(100);
        assert!(result.contains("100"));
    }
}

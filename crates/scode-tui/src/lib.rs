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

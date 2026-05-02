// crates/scode-tui/src/lib.rs

pub mod app;
pub mod event;
pub mod layout;
pub mod status_bar;
pub mod terminal;

pub use app::{App, AppMode};
pub use event::run_app;
pub use status_bar::{format_token_count, StatusBarState, StatusIndicator};
pub use terminal::{restore_terminal, setup_terminal};

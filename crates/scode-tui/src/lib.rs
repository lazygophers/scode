// crates/scode-tui/src/lib.rs

pub mod app;
pub mod event;
pub mod layout;
pub mod terminal;

pub use app::{App, AppMode};
pub use event::run_app;
pub use terminal::{restore_terminal, setup_terminal};

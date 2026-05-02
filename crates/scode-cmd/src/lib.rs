// crates/scode-cmd/src/lib.rs

pub mod parser;
pub mod registry;
pub mod types;

pub use parser::{is_command, parse_command_input, ParsedCommand};
pub use registry::CommandRegistry;
pub use types::{CommandContext, CommandDef, CommandHandler, CommandResult};

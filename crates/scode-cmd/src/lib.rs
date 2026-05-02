// crates/scode-cmd/src/lib.rs

pub mod builtins;
pub mod parser;
pub mod registry;
pub mod types;

pub use builtins::register_builtin_commands;
pub use parser::{is_command, parse_command_input, ParsedCommand};
pub use registry::CommandRegistry;
pub use types::{CommandContext, CommandDef, CommandHandler, CommandResult};

#[cfg(doctest)]
mod doctest_tests {
    use crate::CommandRegistry;
    use crate::register_builtin_commands;
}

pub mod bus;
pub mod error;
pub mod logging;

// 在 crate 根重新导出核心类型，方便下游 use scode_core::{Result, ScodeError}
pub use error::{Result, ScodeError};

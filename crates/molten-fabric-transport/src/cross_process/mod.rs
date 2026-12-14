//! Capability-scoped cross-process transport artifacts and Iroh shell.

mod canonical;
#[path = "effect/port.rs"]
mod effect_port;
#[path = "iroh/shell.rs"]
mod iroh_shell;

pub(crate) mod exports {
    pub use super::canonical::*;
    pub use super::effect_port::*;
    pub use super::iroh_shell::*;
}

pub use exports::*;

#[cfg(any(test, feature = "test-fixtures"))]
pub mod tests;

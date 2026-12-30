//! Capability-scoped cross-process transport artifacts and Iroh shell.

mod canonical;
mod effect;
#[path = "iroh/mod.rs"]
mod quic;

pub(crate) mod exports {
    pub use super::canonical::*;
    pub use super::effect::*;
    pub use super::quic::*;
}

pub use exports::*;

#[cfg(any(test, feature = "test-fixtures"))]
pub mod tests;

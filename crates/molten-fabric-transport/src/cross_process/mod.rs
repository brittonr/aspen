//! Capability-scoped cross-process transport artifacts and Iroh shell.

mod canonical;
mod effect;
mod iroh;

pub(crate) mod exports {
    pub use super::canonical::*;
    pub use super::effect::*;
    pub use super::iroh::*;
}

pub use exports::*;

#[cfg(any(test, feature = "test-fixtures"))]
pub mod tests;

//! Logical service supervision: links, monitors, bounded restart, owned-state cleanup, and the
//! supervision report, replay and gate receipt.
//!
//! A run is a pure function of its suite: one failure marker, the failure status and lifecycle
//! receipt, one notification per monitor in monitor-ref order, the restart decision, a restart
//! demand when it passes, and owned-state cleanup with retention input when it does not. Records
//! are canonical `PackedValue`s whose identities match the shell's before extraction.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod codec;
mod episode;
mod intake;
mod recovery;
mod review;
mod sample;
mod types;

pub use episode::*;
pub use intake::*;
pub use review::*;
pub use sample::*;
pub use types::*;

#[cfg(test)]
mod tests;

//! Lifecycle states, actions and the transition relation; transition records, receipts and trace
//! events; turn-failure rollback and scope-cleanup receipts over the dataspace kernel; monitor
//! receipts and supervisor decisions; probe and restart governance; service demand admission; and
//! the service-state assertion projection.
//!
//! Every record is built on canonical packed Preserves, so its bytes and `blake3:` identity are
//! the ones the `molten` shell produced before the extraction. Text rendering stays in the shell.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod governance;
mod graph;
mod outcomes;
mod records;
mod shared;
mod transitions;
mod values;
mod verify;
mod vocabulary;

#[cfg(test)]
mod tests;

pub use governance::budget::*;
pub use governance::health::*;
pub use graph::*;
pub use outcomes::rollback::*;
pub use outcomes::supervision::*;
pub use records::*;
pub use shared::admission::*;
pub use shared::table::*;
pub use shared::union::*;
pub use transitions::*;
pub use verify::validate_transition_receipt;
pub use vocabulary::*;

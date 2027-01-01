//! The shell's binding of the `molten-resources-core` record, informer, placement, and reconcile
//! laws: each keeps the `molten_node_host::error::Result` signature and converts a kernel refusal
//! with `Failure::from_kernel`, so its class (`InvalidHarness`) and exact text are unchanged.

mod records;
mod runtime;

pub use self::records::*;
pub use self::runtime::*;

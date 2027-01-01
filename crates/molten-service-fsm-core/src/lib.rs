#![feature(register_tool)]
#![register_tool(octet)]
// Library builds are `#![no_std]` + `alloc`; the unit-test harness keeps the standard library.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
// The no_std build swaps the standard prelude for `core`'s plus the `alloc` items the standard
// prelude would otherwise provide, so every module keeps one source form under both profiles.

//! Pure service, node service and lifecycle state-machine kernel for Aspen.
//!
//! The crate owns the service and lifecycle transitions the `molten` shell re-exports:
//!
//! - `roster`: service manifests, demands, statuses, supervisors, links, monitors, restart policies
//!   and decisions, lifecycle and cleanup receipts;
//! - `worker`: the worker runtime that starts demanded services over the dataspace kernel's
//!   `RuntimeState`, with its suite, report and replay records;
//! - `watchdog`: links, monitors, restart budgets, owned-state cleanup and the supervision report,
//!   replay and gate receipt;
//! - `fsm`: the node service state machine and its transition receipts;
//! - `bindings`: the pure node config and adapter-binding builders;
//! - `profile`: backed and local-default node profile resolution;
//! - `phases`: lifecycle states, actions, transition receipts, trace events, turn failures, scope
//!   cleanup, supervisor decisions and service-state projection;
//! - `denial`: the typed denials the shell maps back to its `Failure`.
//!
//! It links no Tokio, Redb, Iroh, Syndicate, clock, entropy, filesystem or network code. Canonical
//! bytes and BLAKE3 identities are byte-identical to the shell's before extraction. Text
//! rendering and the `IOValue` bridges stay in the shell.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]

extern crate alloc;

#[cfg(not(test))]
#[allow(
    unused_imports,
    reason = "rustc's unused-import analysis does not count type names resolved through the prelude"
)]
pub(crate) mod prelude {
    pub use alloc::borrow::ToOwned;
    pub use alloc::boxed::Box;
    pub use alloc::format;
    pub use alloc::string::String;
    pub use alloc::string::ToString;
    pub use alloc::vec;
    pub use alloc::vec::Vec;
}

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[path = "auto_containment/mod.rs"]
mod response;

pub mod auto_containment {
    pub use crate::response::*;
}
pub mod bindings;
#[path = "error.rs"]
pub mod denial;
pub mod fsm;
pub mod phases;
pub mod profile;
#[path = "service/records/mod.rs"]
pub mod roster;
#[path = "service/supervision/mod.rs"]
pub mod watchdog;
mod wire;
#[path = "service/runtime/mod.rs"]
pub mod worker;

#![feature(register_tool)]
#![register_tool(octet)]
// Library builds are `#![no_std]` + `alloc`; the unit-test harness keeps the standard library.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
// The no_std build swaps the standard prelude for `core`'s plus the `alloc` items the standard
// prelude would otherwise provide, so every module keeps one source form under both profiles.

//! Pure runtime dataspace kernel for Aspen.
//!
//! The crate owns the runtime spine the `molten` shell (`src/engine/`) re-exports:
//!
//! - `datum`: `RuntimeValue`, a canonical packed Preserves value with its bytes and identity;
//! - `journal`: steps, staged turn actions, committed records, events and closed turn causes;
//! - `dataspace`: the dataspace state machine (turn commit and rollback, facets, recorded clock and
//!   random effects, snapshot restore and strict decode, service demand, local routing);
//! - `predicates`: bounded predicates with canonical receipts;
//! - `carrier`: envelopes and their checked actor, capability and evidence wrappers;
//! - `spine`: contract selection, Basalt UCAN authority receipts and policy gates;
//! - `ingress`: capability admission bound to `RuntimeValue`;
//! - `fault` and `denial`: typed denials the shell maps back to its `Failure`.
//!
//! It links no Tokio, Redb, Iroh, Syndicate, clock, entropy, filesystem or network code. Canonical
//! bytes and BLAKE3 identities are byte-identical to the shell's before extraction. Text
//! rendering, tracing, the Syndicate reference harness and the vat fixtures stay in the shell.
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

pub mod carrier;
pub mod continuity {
    pub use crate::lineage::*;
}
pub mod dataspace;
#[path = "value.rs"]
pub mod datum;
pub mod denial;
pub mod fault;
pub mod federated {
    pub use crate::mesh::*;
}
pub mod ingress;
#[path = "turn/mod.rs"]
pub mod journal;
#[path = "continuity/mod.rs"]
mod lineage;
#[path = "federated.rs"]
mod mesh;
mod packed;
pub mod predicates;
pub mod spine;

#[cfg(test)]
mod tests;

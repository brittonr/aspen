//! Workload-neutral Continuity and Workspace Synit/SAM dataspace namespaces and lease-bound
//! convergent retraction (`#![no_std]` + `alloc`).
//!
//! Enforces explicit namespace isolation, canonical `onix.mesh.aspen.assertion.v1` schema-ref
//! allowlists, strict `molten-preserves-core` shape/depth/byte ceilings, and deterministic
//! convergent retraction on owner disconnect, generation rotation, authority loss, or lease expiry
//! using strictly injected logical time.

mod machine;
mod receipts;
mod retract;
#[path = "namespace.rs"]
mod scope;
#[cfg(test)]
mod tests;

pub use self::machine::*;
pub use self::receipts::*;
pub use self::retract::*;
pub use self::scope::*;

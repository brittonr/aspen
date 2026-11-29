//! Bounded Molten chain projection and operation-identity accounting.
//!
//! The optional `chaoscontrol-conformance` consumer encodes committed-apply
//! facts for the pinned producer contract, imports bounded instrumentation
//! data, and imports signed ChaosControl guest-execution bundles as external
//! supporting evidence. Projection never attests to execution; an imported
//! guest bundle is bounded KVM evidence under disposable trust, never authority.

mod identity;
mod ledger;
mod projection;

#[cfg(feature = "chaoscontrol-conformance")]
pub mod conformance;

pub use identity::*;
pub use ledger::*;
pub use projection::*;

#[cfg(test)]
mod tests;

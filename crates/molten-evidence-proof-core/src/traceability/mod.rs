//! Requirement traceability: requirements extracted from specs, receipt-backed coverage from
//! verification runs and aggregate proofs, layered proof composition, deny-path matrices, and the
//! traceability manifest and gate.
//!
//! Spec and JUnit scanning stays in the `molten` CLI shell; this kernel derives coverage and
//! decisions from the parsed inputs and emits canonical receipts and diagnostics.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod checks;
mod composition;
mod encode;
mod model;
mod tracking;

pub use checks::*;
pub use composition::obligations::*;
pub use composition::proofs::*;
pub use composition::refusals::*;
pub use composition::report::*;
pub use composition::tiers::*;
pub use encode::*;
pub use model::*;
pub use tracking::assembly::*;
pub use tracking::runs::*;

#[cfg(test)]
mod tests;

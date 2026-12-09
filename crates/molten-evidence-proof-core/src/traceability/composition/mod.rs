//! Proof composition over one subject: aggregate obligations, layered proofs, deny-path matrices,
//! and the proof readbacks rendered over a traceability manifest.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(super) mod obligations;
pub(super) mod proofs;
pub(super) mod refusals;
pub(super) mod report;
pub(super) mod tiers;

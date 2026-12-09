//! Requirement tracking: verification-run receipts and their coverage, per-requirement entries,
//! and the traceability manifest, gate and summary assembled from them.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(super) mod assembly;
mod entries;
mod fields;
pub(super) mod runs;

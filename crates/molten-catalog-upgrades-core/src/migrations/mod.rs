//! Upgrade sessions (`molten_catalog_upgrades_core::migrations`): plans, tasks, receipts, name
//! pointers and compatibility windows as canonical values, and every decision over them — plan
//! admission and its strict Octet source-gate binding, per-kind task outcomes, task order and
//! cutover readiness, session drain readiness, the no-mutation boundary of denials, rollback, and
//! cleanup admission.
//!
//! The `molten` shell (`src/upgrades/`) owns the capability-rooted upgrade store, the ledger and
//! artifact registry walks, Octet gate validation, text syntax, and `IOValue` bridges. Store-backed
//! inputs reach the kernel as explicit values or through the [`TaskCompletion`] and
//! [`SourceGatePort`] ports.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod addressing;
mod canary;
mod charter;
mod chores;
mod codec;
mod gating;
mod issuance;
mod limits;
mod records;
mod ripple;

pub mod shadow_rebase {
    pub use super::canary::*;
}

#[cfg(test)]
mod tests;

pub use addressing::*;
pub use canary::*;
pub use charter::*;
pub use chores::*;
pub(crate) use codec::numerals::*;
pub use codec::*;
pub use gating::*;
pub use issuance::*;
pub use limits::*;
pub use records::*;
pub use ripple::*;

//! Bounded runtime predicates over turns, patterns, promises, references and authority.
//!
//! Every evaluator returns a canonical receipt whose identity is BLAKE3 over its canonical packed
//! Preserves value, byte-identical to the receipts the `molten` shell produced before extraction.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[path = "domains/attestation.rs"]
pub(crate) mod attestation;
#[path = "domains/capability.rs"]
pub(crate) mod capability;
#[path = "domains/custody.rs"]
pub(crate) mod custody;
#[path = "rules/delta.rs"]
pub(crate) mod delta;
#[path = "rules/distance.rs"]
pub(crate) mod distance;
#[path = "rules/eventual.rs"]
pub(crate) mod eventual;
#[path = "domains/ledger.rs"]
pub(crate) mod ledger;
pub(crate) mod matcher;
#[path = "domains/observation.rs"]
pub(crate) mod observation;
#[path = "domains/services.rs"]
pub(crate) mod services;
mod sets;
#[path = "rules/settlement.rs"]
pub(crate) mod settlement;
pub(crate) mod shapes;
#[path = "rules/teardown.rs"]
pub(crate) mod teardown;
pub(crate) mod vocabulary;

mod domain_api {
    pub use super::attestation::*;
    pub use super::capability::*;
    pub use super::custody::*;
    pub use super::ledger::*;
    pub use super::matcher::*;
    pub use super::observation::*;
    pub use super::services::*;
}

mod rule_api {
    pub use super::delta::*;
    pub use super::distance::*;
    pub use super::eventual::*;
    pub use super::settlement::*;
    pub use super::shapes::*;
    pub use super::teardown::*;
    pub use super::vocabulary::*;
}

pub use domain_api::*;
pub use rule_api::*;

#[cfg(test)]
mod tests;

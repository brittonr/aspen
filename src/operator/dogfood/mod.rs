//! Operator dogfood workflow records and local-node runner.
//!
//! Text rendered by `operator_dogfood_summary` is a non-normative view. The
//! canonical pass/fail evidence is the Preserves report, checkpoint, and gate
//! receipt graph emitted by this module.

pub mod digest;

#[path = "run/mod.rs"]
mod exec;
mod model;
mod packs;
mod promo;
mod wire;

mod staging;
mod storage;

mod runtime_exports {
    pub use super::exec::dispatch::*;
    pub use super::exec::steps::*;
    pub use super::exec::verdicts::*;
    pub use super::exec::views::*;
    pub use super::model::catalog::*;
    pub use super::model::intake::*;
    pub use super::model::ledger::*;
    pub use super::model::specs::*;
    pub use super::model::*;
}
mod promo_exports {
    pub use super::promo::attest::*;
    pub use super::promo::keys::*;
    pub use super::promo::policies::*;
    pub use super::promo::promote::*;
    pub use super::promo::signing::*;
    pub use super::storage::*;
}

use self::exec::actions::*;
use self::packs::bundles::*;
use self::packs::guards::*;
use self::packs::seals::*;
pub use self::promo_exports::*;
pub use self::runtime_exports::*;
use self::staging::*;
use self::wire::checking::*;
use self::wire::framing::*;
use self::wire::packing::*;
use self::wire::parsing::*;
use self::wire::records::*;
use self::wire::sweep::*;

#[cfg(test)]
mod tests;

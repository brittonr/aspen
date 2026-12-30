//! Operator dogfood workflow records and local-node runner.
//!
//! Text rendered by `operator_dogfood_summary` is a non-normative view. The
//! canonical pass/fail evidence is the Preserves report, checkpoint, and gate
//! receipt graph emitted by this module.

pub mod digest;

mod model;
mod packs;
mod promo;
mod run;
mod wire;

mod staging;
mod storage;

pub use self::model::catalog::*;
pub use self::model::intake::*;
pub use self::model::ledger::*;
pub use self::model::specs::*;
pub use self::model::*;
use self::packs::bundles::*;
use self::packs::guards::*;
use self::packs::seals::*;
pub use self::promo::attest::*;
pub use self::promo::keys::*;
pub use self::promo::policies::*;
pub use self::promo::promote::*;
pub use self::promo::signing::*;
use self::run::actions::*;
pub use self::run::dispatch::*;
pub use self::run::steps::*;
pub use self::run::verdicts::*;
pub use self::run::views::*;
use self::staging::*;
pub use self::storage::*;
use self::wire::checking::*;
use self::wire::framing::*;
use self::wire::packing::*;
use self::wire::parsing::*;
use self::wire::records::*;

#[cfg(test)]
mod tests;

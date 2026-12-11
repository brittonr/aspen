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

use self::model::catalog;
use self::model::intake;
use self::model::ledger;
use self::model::specs;
use self::packs::bundles;
use self::packs::guards;
use self::packs::seals;
use self::promo::attest;
use self::promo::keys;
use self::promo::policies;
use self::promo::promote;
use self::promo::signing;
use self::run::actions;
use self::run::dispatch;
use self::run::steps;
use self::run::verdicts;
use self::run::views;
use self::wire::checking;
use self::wire::framing;
use self::wire::packing;
use self::wire::parsing;
use self::wire::records;
#[path = "../parts/dogfood/p021/body.rs"]
mod staging;
#[path = "../parts/dogfood/p008/body.rs"]
mod storage;

use self::actions::*;
pub use self::attest::*;
use self::bundles::*;
pub use self::catalog::*;
use self::checking::*;
pub use self::dispatch::*;
use self::framing::*;
use self::guards::*;
pub use self::intake::*;
pub use self::keys::*;
pub use self::ledger::*;
pub use self::model::*;
use self::packing::*;
use self::parsing::*;
pub use self::policies::*;
pub use self::promote::*;
use self::records::*;
use self::seals::*;
pub use self::signing::*;
pub use self::specs::*;
use self::staging::*;
pub use self::steps::*;
pub use self::storage::*;
pub use self::verdicts::*;
pub use self::views::*;

#[cfg(test)]
mod tests;

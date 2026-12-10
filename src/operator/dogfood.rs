//! Operator dogfood workflow records and local-node runner.
//!
//! Text rendered by `operator_dogfood_summary` is a non-normative view. The
//! canonical pass/fail evidence is the Preserves report, checkpoint, and gate
//! receipt graph emitted by this module.

#[path = "dogfood/digest.rs"]
pub mod digest;

#[path = "dogfood/run/actions.rs"]
mod actions;
#[path = "dogfood/promo/attest.rs"]
mod attest;
#[path = "dogfood/packs/bundles.rs"]
mod bundles;
#[path = "dogfood/model/catalog.rs"]
mod catalog;
#[path = "dogfood/wire/checking.rs"]
mod checking;
#[path = "dogfood/run/dispatch.rs"]
mod dispatch;
#[path = "dogfood/wire/framing.rs"]
mod framing;
#[path = "dogfood/packs/guards.rs"]
mod guards;
#[path = "dogfood/model/intake.rs"]
mod intake;
#[path = "dogfood/promo/keys.rs"]
mod keys;
#[path = "dogfood/model/ledger.rs"]
mod ledger;
#[path = "dogfood/model/model.rs"]
mod model;
#[path = "dogfood/wire/packing.rs"]
mod packing;
#[path = "dogfood/wire/parsing.rs"]
mod parsing;
#[path = "dogfood/promo/policies.rs"]
mod policies;
#[path = "dogfood/promo/promote.rs"]
mod promote;
#[path = "dogfood/wire/records.rs"]
mod records;
#[path = "dogfood/packs/seals.rs"]
mod seals;
#[path = "dogfood/promo/signing.rs"]
mod signing;
#[path = "dogfood/model/specs.rs"]
mod specs;
#[path = "parts/dogfood/p021/body.rs"]
mod staging;
#[path = "dogfood/run/steps.rs"]
mod steps;
#[path = "parts/dogfood/p008/body.rs"]
mod storage;
#[path = "dogfood/run/verdicts.rs"]
mod verdicts;
#[path = "dogfood/run/views.rs"]
mod views;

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
#[path = "dogfood/tests/mod.rs"]
mod tests;

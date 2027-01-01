//! Snapshot-bound, bounded explanations for the selected release-dependency
//! diagnostic families, `LockDrift` and `MissingArchiveReceipt`.
//!
//! The explanation is a view over the same immutable [`ReleaseDependencyInput`]
//! the validator decides on. Every evaluation starts fresh from one snapshot and
//! binds its result to that snapshot's identity, the rule revision, the declared
//! collection states and the limits. It grants no authority: a refused or
//! incomplete evaluation carries no report, and a completed report only mirrors
//! [`validate_release_dependencies`] for the same snapshot.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod audit;
mod engine;
mod fingerprint;
mod grammar;
mod results;
mod scan;
#[cfg(test)]
mod trials;
mod types;

pub use self::audit::*;
pub use self::engine::*;
pub use self::grammar::*;
pub use self::results::*;
pub use self::types::*;
use super::*;

const FIELD_RULE_DEPTH: u8 = 1;
const ABSENCE_RULE_DEPTH: u8 = 2;
const REPORTED_ABSENT_VALUE: &str = "false";

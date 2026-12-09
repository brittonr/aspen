//! Resource reconciliation controllers — pure deterministic planning core, work queue, and
//! effect commit receipts.
//!
//! Adapts the Kubernetes controller/operator reconcile loop but preserves Aspen's functional-core /
//! imperative-shell boundary. The core produces a no-op, action plan, retry plan, or denial from
//! explicit input summaries.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod backlog;
mod encode;
mod model;
mod planner;

pub use backlog::*;
pub use encode::*;
pub use model::*;
use molten_preserves_core::build::*;
pub use planner::*;

use crate::checks::*;
use crate::codec::*;
use crate::refusal::*;

pub const MAX_DEPENDENCIES: usize = 256;
pub const MAX_EFFECT_INTENTS: usize = 128;
pub const MAX_BACKOFF_ATTEMPTS: u64 = 10_000;
pub const MAX_COALESCE_EVENTS: usize = 64;
const _: () = assert!(MAX_DEPENDENCIES > 0);
const _: () = assert!(MAX_EFFECT_INTENTS > 0);
const _: () = assert!(MAX_BACKOFF_ATTEMPTS > 0);

//! Placement governance — resource requests, limits, quotas, priority, constraints, taints,
//! tolerations, and capacity evidence.
//!
//! Borrows scheduling ideas from Kubernetes but expresses them in canonical Preserves/capability
//! terms.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod constraints;
mod model;
mod sizing;

pub use constraints::*;
pub use model::*;
use molten_preserves_core::bounded::VecSink;
pub use sizing::*;

use crate::checks::*;
use crate::refusal::*;

pub const MAX_CONSTRAINTS: usize = 64;
pub const MAX_TAINT_TOLERATION_PAIRS: usize = 32;
const _: () = assert!(MAX_CONSTRAINTS > 0);
const _: () = assert!(MAX_TAINT_TOLERATION_PAIRS > 0);

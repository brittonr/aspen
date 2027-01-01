//! Pure bounded-execution fabric contracts.
//!
//! This module owns deterministic profile, request, authority, resource,
//! lifecycle, completion-linkage, and reconciliation decisions. It performs no
//! filesystem, process, environment, clock, network, or persistence effects.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod admission;
mod lifecycle;
mod model;

#[cfg(test)]
mod tests;

pub use admission::*;
pub use lifecycle::*;
pub use model::*;

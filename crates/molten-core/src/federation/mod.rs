//! Receiver-owned, bounded federation decisions. No effect or merge authority.
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod lifecycle;
mod model;
mod planner;
pub use lifecycle::*;
pub use model::*;
pub use planner::*;

#[cfg(test)]
mod tests;

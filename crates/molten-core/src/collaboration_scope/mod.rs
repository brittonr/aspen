//! Pure collaboration membership and resource ownership, separate from node membership.
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod admission;
mod identity;
mod model;
mod transition;

pub use admission::*;
pub use identity::*;
pub use model::*;
pub use transition::*;

#[cfg(test)]
mod tests;

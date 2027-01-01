//! Pure authority-neutral semantic-state oracle contracts.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod admission;
pub(crate) mod comparison;
mod compatibility;
mod identity;
mod model;
mod projection;

pub use admission::*;
pub use comparison::*;
pub use compatibility::*;
pub use identity::*;
pub use model::*;
pub use projection::*;

#[cfg(test)]
mod tests;

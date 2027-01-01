//! Pure world-branch authority planning and activation admission.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod activation;
mod mapping;
mod model;
mod promotion;

pub use activation::*;
pub use mapping::*;
pub use model::*;
pub use promotion::*;

#[cfg(test)]
mod tests;

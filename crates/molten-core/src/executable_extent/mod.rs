//! Pure executable-extent consumer admission.
//!
//! This module receives decoded bundle, remeasurement, runtime, and authority
//! facts. It performs no file, mapping, clock, network, or policy I/O.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod admission;
mod model;

pub use admission::admit_code_profile;
pub use model::*;

#[cfg(test)]
mod tests;

//! Pure world benchmark profiles, exact metrics, and extraction decisions.
//!
//! The core classifies supplied observations. It performs no measurement, I/O,
//! deletion, dependency selection, or repository creation.

#![cfg_attr(
    feature = "nightly-lints",
    allow(
        tigerstyle::non_trait_imports,
        reason = "the benchmark core composes one closed public protocol vocabulary"
    )
)]
#![cfg_attr(
    feature = "nightly-lints",
    allow(
        tigerstyle::path_segment_repetition,
        reason = "world benchmark names remain explicit at product boundaries"
    )
)]

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod decision;
mod identity;
mod model;
mod validation;

pub use decision::*;
pub use identity::*;
pub use model::*;
pub use validation::*;

#[cfg(test)]
mod tests;

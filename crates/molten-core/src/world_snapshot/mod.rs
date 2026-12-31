#![cfg_attr(
    feature = "nightly-lints",
    allow(
        tigerstyle::borrowed_argument_types,
        tigerstyle::non_trait_imports,
        tigerstyle::path_segment_repetition,
        reason = "the bounded pure snapshot protocol keeps closed DTO names and validators together for review"
    )
)]

//! Pure execution-snapshot profile, compatibility, restore, and clone planning.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod identity;
mod model;
mod operation;
mod validation;

pub use identity::*;
pub use model::*;
pub use operation::*;
pub use validation::*;

#[cfg(test)]
mod tests;

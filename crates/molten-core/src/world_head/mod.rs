#![cfg_attr(
    feature = "nightly-lints",
    allow(
        tigerstyle::non_trait_imports,
        reason = "the world-head core composes explicit claim, Choregraph, policy, and conflict DTOs"
    )
)]
#![cfg_attr(
    feature = "nightly-lints",
    allow(
        tigerstyle::path_segment_repetition,
        reason = "public world-head names retain their protocol domain inside the larger runtime core"
    )
)]

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod admission;
mod choregraph;
mod conflict;
mod domain;
mod validation;

pub use conflict::*;
pub use domain::*;
pub use validation::*;

#[cfg(test)]
mod tests;

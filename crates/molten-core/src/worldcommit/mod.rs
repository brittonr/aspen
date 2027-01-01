#![cfg_attr(
    feature = "nightly-lints",
    allow(
        tigerstyle::path_segment_repetition,
        reason = "public world-commit names distinguish this protocol from other commit and root domains"
    )
)]
#![cfg_attr(
    feature = "nightly-lints",
    allow(
        tigerstyle::borrowed_argument_types,
        reason = "bounded validators append typed diagnostics and restore steps, so Vec mutation is part of the contract"
    )
)]

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod capture;
mod model;
mod reference;
mod restore;
mod validation;

pub use capture::*;
pub use model::*;
pub use reference::*;
pub use restore::*;
pub use validation::*;

#[cfg(test)]
mod tests;

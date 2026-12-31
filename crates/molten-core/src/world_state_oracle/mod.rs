//! Pure authority-neutral semantic-state oracle contracts.

#![cfg_attr(
    feature = "nightly-lints",
    allow(
        tigerstyle::non_trait_imports,
        tigerstyle::path_segment_repetition,
        reason = "oracle-qualified public names keep third-party evidence distinct from Molten product state"
    )
)]
#![cfg_attr(
    feature = "nightly-lints",
    allow(
        tigerstyle::borrowed_argument_types,
        reason = "validated source and row validators borrow slice and vector views directly"
    )
)]

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod admission;
mod comparison;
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

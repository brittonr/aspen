//! Pure authority-neutral semantic-state oracle contracts.

#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        tigerstyle::path_segment_repetition,
        reason = "oracle-qualified public names keep third-party evidence distinct from Molten product state"
    )
)]
#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::borrowed_argument_types,
        tigerstyle::unbounded_collection_growth,
        reason = "validated source, row, and diagnostic bounds constrain every mutable collection"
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

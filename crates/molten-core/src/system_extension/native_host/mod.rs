#![cfg_attr(
    feature = "nightly-lints",
    allow(
        tigerstyle::path_segment_repetition,
        reason = "native-host names keep system-extension service facts distinct from generic process facts"
    )
)]
#![cfg_attr(
    feature = "nightly-lints",
    allow(
        tigerstyle::non_trait_imports,
        reason = "the native-host core composes one closed set of system-extension contracts"
    )
)]
#![cfg_attr(
    feature = "nightly-lints",
    allow(
        tigerstyle::borrowed_argument_types,
        reason = "bounded validators append typed issues to caller-owned diagnostic vectors"
    )
)]
// r[impl molten.system_extension.native_host.neutrality]
//! Pure native system-extension host admission and recovery decisions.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod admission;
mod model;
mod recovery;

#[cfg(test)]
mod tests;

pub use admission::*;
pub use model::*;
pub use recovery::*;

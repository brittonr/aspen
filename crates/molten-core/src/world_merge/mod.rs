#![cfg_attr(
    feature = "nightly-lints",
    allow(
        tigerstyle::non_trait_imports,
        reason = "the world-merge core composes explicit diff, schema, handler, conflict, and result DTOs"
    )
)]
#![cfg_attr(
    feature = "nightly-lints",
    allow(
        tigerstyle::path_segment_repetition,
        reason = "world-merge protocol names remain explicit inside the larger runtime core"
    )
)]
#![cfg_attr(
    feature = "nightly-lints",
    allow(
        tigerstyle::borrowed_argument_types,
        reason = "bounded reducers append typed outputs, conflicts, and diagnostics through explicit Vec mutation"
    )
)]

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod admission;
mod diff;
mod handlers;
mod migration;
mod model;
mod planning;

pub use admission::*;
pub use diff::*;
pub use handlers::*;
pub use migration::*;
pub use model::*;
pub use planning::validate_world_merge_plan;

#[cfg(test)]
mod tests;

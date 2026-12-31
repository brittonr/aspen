//! Pure world promotion, release reservation, dispatch, and reconciliation policy.

#![cfg_attr(
    feature = "nightly-lints",
    allow(
        tigerstyle::non_trait_imports,
        reason = "world promotion composes closed protocol and transactional reconciliation DTOs"
    )
)]
#![cfg_attr(
    feature = "nightly-lints",
    allow(
        tigerstyle::path_segment_repetition,
        reason = "world promotion names remain explicit at the authority boundary"
    )
)]

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod dispatch;
mod model;
mod observation;
mod operator;
mod planning;
mod reconciliation;

pub use dispatch::*;
pub use model::*;
pub use observation::*;
pub use operator::*;
pub use planning::*;
pub use reconciliation::*;

#[cfg(test)]
mod tests;

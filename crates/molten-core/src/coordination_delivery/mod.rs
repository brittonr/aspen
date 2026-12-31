//! Pure coordination-delivery policy and transition core.
//!
//! Base FIFO enqueue/dequeue semantics remain in `molten::orchestration`. This
//! module owns only the separately versioned delivery extension. It consumes
//! supplied currentness, logical-time, policy, authority, resource, and
//! evidence facts. It performs no storage, clock, process, network, timer, or
//! observability effects.
//!
//! r[impl molten.coordination_delivery.versioned_extension]

#![cfg_attr(
    feature = "nightly-lints",
    allow(
        tigerstyle::path_segment_repetition,
        reason = "public delivery vocabulary stays explicit at the coordination boundary"
    )
)]

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod identity;
mod model;
mod policy;
mod status;
mod transition;

pub use identity::*;
pub use model::*;
pub use policy::*;
pub use status::*;
pub use transition::*;

#[cfg(test)]
mod tests;

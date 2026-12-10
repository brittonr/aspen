// Library builds are `#![no_std]` + `alloc`; the unit-test harness keeps the standard library.
#![cfg_attr(not(test), no_std)]
// The no_std build swaps the standard prelude for `core`'s plus the `alloc` items the standard
// prelude would otherwise provide, so every module keeps one source form under both profiles.

//! Pure coordination kernel for Aspen's control-plane primitives.
//!
//! The crate owns the coordination vocabulary (services, operations, read-consistency modes and
//! bounds), the committed coordination state (locks, queues, semaphores, rate limits, elections,
//! barriers and the service registry), fencing-token installation, and coordination time: clock
//! samples, the [`chronology::CoordinationClockPort`] a runtime samples once per admitted mutation,
//! sample admission, lease expiry, and the pure re-anchoring core of a clock basis change.
//!
//! It links no Redb, filesystem, clock, entropy, Tokio or `preserves` code. The live node monotonic
//! clock and the Redb persistence adapter stay in the `molten` shell (`src/coordination/`,
//! `src/raft/control/`), which converts the typed [`denial::CoordinationError`] into its `Failure`.
// r[impl molten.coordination.no_std_coordination_and_registry_kernel]

extern crate alloc;

#[cfg(not(test))]
#[allow(
    unused_imports,
    reason = "rustc's unused-import analysis does not count type names resolved through the prelude"
)]
pub(crate) mod prelude {
    pub use alloc::borrow::ToOwned;
    pub use alloc::boxed::Box;
    pub use alloc::format;
    pub use alloc::string::String;
    pub use alloc::string::ToString;
    pub use alloc::vec;
    pub use alloc::vec::Vec;
}

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Builds a [`denial::CoordinationError::Invalid`] from `format!` arguments. Defined before every
/// module so textual macro scoping makes it visible crate-wide without a re-export.
macro_rules! invalid {
    ($($argument:tt)*) => {
        $crate::denial::CoordinationError::Invalid(alloc::format!($($argument)*))
    };
}

// Request and state records live under `record/`, the status and report evidence under
// `evidence/`, clock samples and basis transitions under `timing/`, field checks under `field/`,
// and the control registry under `roster/`.
#[path = "record/snapshot.rs"]
pub mod capture;
#[path = "record/manifest.rs"]
pub mod charter;
#[path = "field/validate.rs"]
pub mod checks;
#[path = "timing/time.rs"]
pub mod chronology;
#[path = "state.rs"]
pub mod committed;
#[path = "record/operation.rs"]
pub mod dedup;
#[path = "error.rs"]
pub mod denial;
#[path = "evidence/summary.rs"]
pub mod digest;
#[path = "status.rs"]
pub mod gatekeeping;
#[path = "record/batch.rs"]
pub mod grouped;
#[path = "runtime.rs"]
pub mod machine;
#[path = "primitive/mod.rs"]
pub mod mechanics;
#[path = "field/packed.rs"]
pub mod packed;
#[path = "record/request.rs"]
pub mod petition;
#[path = "apply/mod.rs"]
pub mod pipeline;
#[path = "evidence/assertion.rs"]
pub mod projection;
#[path = "field/refs.rs"]
pub mod refcheck;
#[path = "timing/clock.rs"]
pub mod regime;
pub mod roster;
#[path = "fixture.rs"]
pub mod scripted;
#[path = "evidence/report.rs"]
pub mod tally;
#[path = "record/tokens.rs"]
pub mod tokens;
#[path = "field/values.rs"]
pub mod values;
pub mod vocab;
#[path = "receipt/mod.rs"]
pub mod voucher;

#[cfg(test)]
mod tests;

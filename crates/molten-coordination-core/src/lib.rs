// Library builds are `#![no_std]` + `alloc`; the unit-test harness keeps the standard library.
#![cfg_attr(not(test), no_std)]
// The no_std build swaps the standard prelude for `core`'s plus the `alloc` items the standard
// prelude would otherwise provide, so every module keeps one source form under both profiles.
#![cfg_attr(not(test), feature(prelude_import))]
#![cfg_attr(not(test), allow(internal_features))]

//! Pure coordination kernel for Aspen's control-plane primitives.
//!
//! The crate owns the coordination vocabulary (services, operations, read-consistency modes and
//! bounds), the committed coordination state (locks, queues, semaphores, rate limits, elections,
//! barriers and the service registry), fencing-token installation, and coordination time: clock
//! samples, the [`time::CoordinationClockPort`] a runtime samples once per admitted mutation,
//! sample admission, lease expiry, and the pure re-anchoring core of a clock basis change.
//!
//! It links no Redb, filesystem, clock, entropy, Tokio or `preserves` code. The live node monotonic
//! clock and the Redb persistence adapter stay in the `molten` shell (`src/coordination/`,
//! `src/raft/control/`), which converts the typed [`error::CoordinationError`] into its `Failure`.
// r[impl molten.coordination.no_std_coordination_and_registry_kernel]

extern crate alloc;

#[cfg(not(test))]
#[allow(
    unused_imports,
    reason = "rustc's unused-import analysis does not count type names resolved through the prelude"
)]
mod no_std_prelude {
    pub use alloc::borrow::ToOwned;
    pub use alloc::boxed::Box;
    pub use alloc::format;
    pub use alloc::string::String;
    pub use alloc::string::ToString;
    pub use alloc::vec;
    pub use alloc::vec::Vec;
    pub use core::prelude::rust_2024::*;
}

#[cfg(not(test))]
#[prelude_import]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// Publishes `$target`, a module mounted under a name its items do not repeat, at the path callers
/// use, as the root crate's `compat_module!` facade does.
macro_rules! compat_module {
    ($name:ident, $target:ident) => {
        pub mod $name {
            pub use super::$target::*;
        }
    };
}

/// Builds an [`error::CoordinationError::Invalid`] from `format!` arguments. Defined before every
/// module so textual macro scoping makes it visible crate-wide without a re-export.
macro_rules! invalid {
    ($($argument:tt)*) => {
        $crate::error::CoordinationError::Invalid(alloc::format!($($argument)*))
    };
}

// Request and state records live under `record/`, the status and report evidence under
// `evidence/`, clock samples and basis transitions under `timing/`, field checks under `field/`,
// and the control registry under `roster/`. Modules whose items repeat their public module name
// are mounted under an internal name and republished at the public path below.
#[doc(hidden)]
#[path = "record/snapshot.rs"]
pub mod capture;
#[doc(hidden)]
#[path = "record/manifest.rs"]
pub mod charter;
#[doc(hidden)]
#[path = "field/validate.rs"]
pub mod checks;
#[doc(hidden)]
#[path = "timing/time.rs"]
pub mod chronology;
#[doc(hidden)]
#[path = "state.rs"]
pub mod committed;
#[doc(hidden)]
#[path = "record/operation.rs"]
pub mod dedup;
#[doc(hidden)]
#[path = "error.rs"]
pub mod denial;
#[doc(hidden)]
#[path = "evidence/summary.rs"]
pub mod digest;
#[doc(hidden)]
#[path = "status.rs"]
pub mod gatekeeping;
#[doc(hidden)]
#[path = "record/batch.rs"]
pub mod grouped;
#[doc(hidden)]
#[path = "runtime.rs"]
pub mod machine;
#[doc(hidden)]
#[path = "primitive/mod.rs"]
pub mod mechanics;
#[path = "field/packed.rs"]
pub mod packed;
#[doc(hidden)]
#[path = "record/request.rs"]
pub mod petition;
#[doc(hidden)]
#[path = "apply/mod.rs"]
pub mod pipeline;
#[doc(hidden)]
#[path = "evidence/assertion.rs"]
pub mod projection;
#[doc(hidden)]
#[path = "field/refs.rs"]
pub mod refcheck;
#[doc(hidden)]
#[path = "timing/clock.rs"]
pub mod regime;
#[doc(hidden)]
pub mod roster;
#[doc(hidden)]
#[path = "fixture.rs"]
pub mod scripted;
#[doc(hidden)]
#[path = "evidence/report.rs"]
pub mod tally;
#[path = "record/tokens.rs"]
pub mod tokens;
#[path = "field/values.rs"]
pub mod values;
pub mod vocab;
#[doc(hidden)]
#[path = "receipt/mod.rs"]
pub mod voucher;

compat_module!(apply, pipeline);
compat_module!(assertion, projection);
compat_module!(batch, grouped);
compat_module!(clock, regime);
compat_module!(error, denial);
compat_module!(fixture, scripted);
compat_module!(manifest, charter);
compat_module!(operation_id, dedup);
compat_module!(primitive, mechanics);
compat_module!(receipt, voucher);
compat_module!(refs, refcheck);
compat_module!(registry, roster);
compat_module!(report, tally);
compat_module!(request, petition);
compat_module!(runtime, machine);
compat_module!(snapshot, capture);
compat_module!(state, committed);
compat_module!(status, gatekeeping);
compat_module!(summary, digest);
compat_module!(time, chronology);
compat_module!(validate, checks);

#[cfg(test)]
mod tests;

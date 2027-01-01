#![feature(register_tool)]
#![register_tool(octet)]
// Library builds are `#![no_std]` + `alloc`; the unit-test harness keeps the standard library.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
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
//! `src/quorum/`), which converts the typed [`denial::ControlError`] into its `Failure`.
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

/// Builds a [`denial::ControlError::Invalid`] from `format!` arguments. Defined before every
/// module so textual macro scoping makes it visible crate-wide without a re-export.
macro_rules! invalid {
    ($($argument:tt)*) => {
        $crate::denial::ControlError::Invalid(alloc::format!($($argument)*))
    };
}

// Request and state records live under `record/`, the status and report evidence under
// `evidence/`, clock samples and basis transitions under `timing/`, field checks under `field/`,
// and the control registry under `roster/`.
#[path = "timing/time.rs"]
mod chronology_inner;
#[path = "committed.rs"]
mod committed_inner;
mod consensus;
#[path = "dedup.rs"]
mod delivery_dedup;
pub mod mechanics;
pub mod pipeline;
#[path = "policy/capture.rs"]
mod policy_capture;
#[path = "policy/charter.rs"]
mod policy_charter;
#[path = "policy/checks.rs"]
mod policy_checks;
#[path = "policy/denial.rs"]
mod policy_denial;
#[path = "policy/digest.rs"]
mod policy_digest;
#[path = "policy/gatekeeping.rs"]
mod policy_gatekeeping;
#[path = "policy/grouped.rs"]
mod policy_grouped;
#[path = "record/tokens.rs"]
mod record_tokens;
pub mod roster;
#[path = "scripted.rs"]
mod scripted_inner;
#[path = "machine.rs"]
mod state_machine;
#[path = "projection.rs"]
mod state_projection;
#[path = "tally.rs"]
mod state_tally;
pub mod voucher;
#[path = "wire/packed.rs"]
mod wire_packed;
#[path = "wire/petition.rs"]
mod wire_petition;
#[path = "wire/refcheck.rs"]
mod wire_refcheck;
#[path = "wire/regime.rs"]
mod wire_regime;
#[path = "wire/values.rs"]
mod wire_values;
#[path = "wire/vocab.rs"]
mod wire_vocab;

mod policy_group {
    pub mod capture {
        pub use crate::policy_capture::*;
    }
    pub mod charter {
        pub use crate::policy_charter::*;
    }
    pub mod checks {
        pub use crate::policy_checks::*;
    }
    pub mod chronology {
        pub use crate::chronology_inner::*;
    }
    pub mod denial {
        pub use crate::policy_denial::*;
    }
    pub mod digest {
        pub use crate::policy_digest::*;
    }
    pub mod gatekeeping {
        pub use crate::policy_gatekeeping::*;
    }
    pub mod grouped {
        pub use crate::policy_grouped::*;
    }
    pub mod tokens {
        pub use crate::record_tokens::*;
    }
}

mod runtime_group {
    pub mod committed {
        pub use crate::committed_inner::*;
    }
    pub mod dedup {
        pub use crate::delivery_dedup::*;
    }
    pub mod machine {
        pub use crate::state_machine::*;
    }
    pub mod projection {
        pub use crate::state_projection::*;
    }
    pub mod replicated {
        pub use crate::consensus::*;
    }
    pub mod scripted {
        pub use crate::scripted_inner::*;
    }
    pub mod tally {
        pub use crate::state_tally::*;
    }
}

mod wire_group {
    pub mod packed {
        pub use crate::wire_packed::*;
    }
    pub mod petition {
        pub use crate::wire_petition::*;
    }
    pub mod refcheck {
        pub use crate::wire_refcheck::*;
    }
    pub mod regime {
        pub use crate::wire_regime::*;
    }
    pub mod values {
        pub use crate::wire_values::*;
    }
    pub mod vocab {
        pub use crate::wire_vocab::*;
    }
}

pub use self::policy_group::*;
pub use self::runtime_group::*;
pub use self::wire_group::*;

#[cfg(test)]
mod tests;

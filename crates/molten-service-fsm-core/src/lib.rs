// Library builds are `#![no_std]` + `alloc`; the unit-test harness keeps the standard library.
#![cfg_attr(not(test), no_std)]
// The no_std build swaps the standard prelude for `core`'s plus the `alloc` items the standard
// prelude would otherwise provide, so every module keeps one source form under both profiles.
#![cfg_attr(not(test), feature(prelude_import))]
#![cfg_attr(not(test), allow(internal_features))]

//! Pure service, node service and lifecycle state-machine kernel for Aspen.
//!
//! The crate owns the service and lifecycle transitions the `molten` shell re-exports:
//!
//! - `service_records`: service manifests, demands, statuses, supervisors, links, monitors, restart
//!   policies and decisions, lifecycle and cleanup receipts;
//! - `service_runtime`: the worker runtime that starts demanded services over the dataspace
//!   kernel's `RuntimeState`, with its suite, report and replay records;
//! - `service_supervision`: links, monitors, restart budgets, owned-state cleanup and the
//!   supervision report, replay and gate receipt;
//! - `node_service_fsm`: the node service state machine and its transition receipts;
//! - `node_runtime`: the pure node config and adapter-binding builders;
//! - `node_profile_config`: backed and local-default node profile resolution;
//! - `lifecycle`: lifecycle states, actions, transition receipts, trace events, turn failures,
//!   scope cleanup, supervisor decisions and service-state projection;
//! - `error`: the typed denials the shell maps back to its `Failure`.
//!
//! It links no Tokio, Redb, Iroh, Syndicate, clock, entropy, filesystem or network code. Canonical
//! bytes and BLAKE3 identities are byte-identical to the shell's before extraction. Text
//! rendering and the `IOValue` bridges stay in the shell.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]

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

#[doc(hidden)]
#[path = "node/bindings/mod.rs"]
pub mod bindings;
#[doc(hidden)]
#[path = "error.rs"]
pub mod denial;
#[doc(hidden)]
#[path = "node/fsm/mod.rs"]
pub mod fsm;
#[doc(hidden)]
#[path = "lifecycle/mod.rs"]
pub mod phases;
#[doc(hidden)]
#[path = "node/profile/mod.rs"]
pub mod profile;
#[doc(hidden)]
#[path = "service/records/mod.rs"]
pub mod roster;
#[doc(hidden)]
#[path = "service/supervision/mod.rs"]
pub mod watchdog;
mod wire;
#[doc(hidden)]
#[path = "service/runtime/mod.rs"]
pub mod worker;

compat_module!(error, denial);
compat_module!(lifecycle, phases);
compat_module!(node_profile_config, profile);
compat_module!(node_runtime, bindings);
compat_module!(node_service_fsm, fsm);
compat_module!(service_records, roster);
compat_module!(service_runtime, worker);
compat_module!(service_supervision, watchdog);

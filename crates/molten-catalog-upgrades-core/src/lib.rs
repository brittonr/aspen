// Library builds are `#![no_std]` + `alloc`; the unit-test harness keeps the standard library.
#![cfg_attr(not(test), no_std)]
// The no_std build swaps the standard prelude for `core`'s plus the `alloc` items the standard
// prelude would otherwise provide, so every module keeps one source form under both profiles.
#![cfg_attr(not(test), feature(prelude_import))]
#![cfg_attr(not(test), allow(internal_features))]

//! Pure catalog, upgrade, plugin, secret-policy, and peer bootstrap kernels for Aspen.
//!
//! The crate owns catalog filter, query, and result values and their summaries; upgrade plans,
//! tasks, and receipts; plugin manifests, admission, and lifecycle receipts; secret policy,
//! redaction, encrypted references, and markers; and peer bootstrap negotiation, sessions,
//! handoff, promotion, and subscriptions. Canonical values are `molten-preserves-core` packed
//! values. It links no filesystem, clock, environment, or `preserves` crate code: the `molten`
//! shells (`src/catalog/`, `src/upgrades/`, `src/plugin/`, `src/secrets/`, `src/peer/`) own the
//! registry, ledger, and chunk walks, stores, `Path` roots, text syntax, and fixtures. Errors are
//! the typed [`failure::KernelError`]; the shell maps each class to its `Failure`.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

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
pub mod extension;
pub mod failure;
#[doc(hidden)]
pub mod inventory;
#[doc(hidden)]
pub mod migrations;
#[doc(hidden)]
pub mod peering;
#[doc(hidden)]
pub mod vault;

compat_module!(catalog, inventory);
compat_module!(peer, peering);
compat_module!(plugin, extension);
compat_module!(secrets, vault);
compat_module!(upgrades, migrations);

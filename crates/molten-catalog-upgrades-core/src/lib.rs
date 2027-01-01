#![feature(register_tool)]
#![register_tool(octet)]
// Library builds are `#![no_std]` + `alloc`; the unit-test harness keeps the standard library.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
// The no_std build swaps the standard prelude for `core`'s plus the `alloc` items the standard
// prelude would otherwise provide, so every module keeps one source form under both profiles.

//! Pure catalog, upgrade, plugin, secret-policy, and peer bootstrap kernels for Aspen.
//!
//! The crate owns catalog filter, query, and result values and their summaries; upgrade plans,
//! tasks, and receipts; plugin manifests, admission, and lifecycle receipts; secret policy,
//! redaction, encrypted references, and markers; and peer bootstrap negotiation, sessions,
//! handoff, promotion, and subscriptions. Canonical values are `molten-preserves-core` packed
//! values. It links no filesystem, clock, environment, or `preserves` crate code: the `molten`
//! shells (`src/inventory/`, `src/upgrades/`, `src/extension/`, `src/vault/`, `src/peering/`) own
//! the registry, ledger, and chunk walks, stores, `Path` roots, text syntax, and fixtures. Errors
//! are the typed [`failure::KernelError`]; the shell maps each class to its `Failure`.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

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

pub mod extension;
pub mod failure;
pub mod inventory;
pub mod migrations;
pub mod peering;
pub mod vault;

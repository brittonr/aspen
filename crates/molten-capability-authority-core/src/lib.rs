#![feature(register_tool)]
#![register_tool(octet)]
// Library builds are `#![no_std]` + `alloc`; the unit-test harness keeps the standard library.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
// The no_std build swaps the standard prelude for `core`'s plus the `alloc` items the standard
// prelude would otherwise provide, so every module keeps one source form under both profiles.

//! Pure capability and authority kernel for Aspen.
//!
//! The crate owns capability tokens and UCAN verification receipts (`credential::tokens`), claim
//! selectors, claim admission and downstream claim use (`credential::claim`), authority identity,
//! grant currentness, admission, gatekeeper live refs and revocation cleanup (`delegation`), and
//! effect manifests, handler bindings, effect handles and their attenuation (`actions`). Each
//! module builds and parses its canonical records, sharing the field builders and readers in
//! `wire`. It links no filesystem, network, clock or `preserves::IOValue` code: records are
//! canonical packed Preserves (`molten_preserves_core::model::PackedValue`) and identities are
//! BLAKE3 over their canonical bytes. Record types that carry their canonical value are generic
//! over the value representation (`V`, defaulting to `PackedValue`), so the `molten` shell keeps
//! its `IOValue` facade types as aliases and converts with `try_map_value`. Errors are the typed
//! [`denial::AuthorityError`].
// r[impl molten.authority.no_std_capability_authority_kernel]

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

#[macro_use]
mod carrier;

pub mod actions;
pub mod cadence;
#[path = "continuity_lease/mod.rs"]
mod session;
pub mod continuity_lease {
    pub use super::session::*;
}
pub mod credential;
pub mod delegation;
pub mod denial;
#[path = "fleet_policy/mod.rs"]
mod governance;
pub mod fleet_policy {
    pub use super::governance::*;
}
mod rollover;
pub mod hot_rotation {
    pub use super::rollover::*;
}
mod enrollment;
pub mod isolation;
pub mod join_token {
    pub use super::enrollment::*;
}
#[path = "noble_admit_core/mod.rs"]
mod gatekeeper;
pub mod noble_admit_core {
    pub use super::gatekeeper::*;
}
pub mod onboarding;
pub mod wire;
#[path = "zero_trust/mod.rs"]
mod zt;
pub mod zero_trust {
    pub use super::zt::*;
}

pub use crate::fleet_policy::QuorumAuthPolicy;
pub use crate::noble_admit_core::PinnedTrustRoot;

#[cfg(test)]
mod tests;

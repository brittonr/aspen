//! Plugin host records and decisions (public alias `plugin`).
//!
//! The host is receipt-first: install does not grant runtime authority, activation requires
//! separate permission and executor evidence, and hostcalls are admitted only through declared refs
//! or manifest-bound extension contracts with typed capability grants. This module owns manifest
//! admission, every receipt's canonical record and parser, extension contract negotiation and
//! compatibility, the plugin-hostcall-receipt and extension-contract boundary schemas, the
//! lifecycle state machine, and the operator summaries. The `molten` shell (`src/extension/`) owns
//! registry and ledger I/O: artifact presence for install, and the fixture that installs and
//! imports artifacts.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub mod border;
mod digest;
mod docket;
mod gate;
mod machine;
mod pact;
mod vocab;
mod warrant;
mod wire;

#[cfg(test)]
mod tests;

mod host_surface {
    pub use super::digest::*;
    pub use super::docket::charter::*;
    pub use super::docket::phase::*;
    pub use super::docket::setup::*;
    pub use super::docket::swap::*;
    pub use super::docket::vitals::*;
    pub use super::gate::ticket::*;
    pub use super::machine::*;
    pub use super::vocab::*;
}

mod pact_surface {
    pub use super::pact::accord::*;
    pub use super::pact::decode::*;
    pub use super::pact::drift::*;
    pub use super::pact::forge::plugin_contract_value;
    pub use super::pact::terms::*;
    pub use super::warrant::decode::*;
    pub use super::warrant::encode::plugin_capability_grant_value;
    pub use super::warrant::shape::*;
}

pub use self::host_surface::*;
pub use self::pact_surface::*;

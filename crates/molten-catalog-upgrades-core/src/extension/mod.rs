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

pub use self::digest::*;
pub use self::docket::charter::*;
pub use self::docket::phase::*;
pub use self::docket::setup::*;
pub use self::docket::swap::*;
pub use self::docket::vitals::*;
pub use self::gate::ticket::*;
pub use self::machine::PluginLifecycleEvaluationKind;
pub use self::machine::PluginLifecycleEvent;
pub use self::machine::PluginLifecycleState;
pub use self::machine::PluginLifecycleStateDecision;
pub use self::machine::PluginLifecycleStateInput;
pub use self::machine::evaluate_plugin_lifecycle_state;
pub use self::pact::accord::*;
pub use self::pact::decode::*;
pub use self::pact::drift::*;
pub use self::pact::forge::plugin_contract_value;
pub use self::pact::terms::PluginConformance;
pub use self::pact::terms::PluginConformanceInput;
pub use self::pact::terms::PluginContract;
pub use self::pact::terms::PluginContractInput;
pub use self::pact::terms::PluginHostcallDescriptor;
pub use self::pact::terms::PluginHostcallDescriptorInput;
pub use self::vocab::PLUGIN_DECISION_DENY;
pub use self::vocab::PLUGIN_DECISION_PASS;
pub use self::vocab::PLUGIN_HOST_ABI_VERSION;
pub use self::vocab::PLUGIN_INITIAL_TURN;
pub use self::vocab::PLUGIN_PROFILE_DEVELOPMENT;
pub use self::vocab::PLUGIN_PROFILE_PRODUCTION;
pub use self::warrant::decode::*;
pub use self::warrant::encode::plugin_capability_grant_value;
pub use self::warrant::shape::*;

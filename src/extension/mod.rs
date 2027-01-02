//! Plugin host lifecycle records and deterministic local lifecycle runner (`molten::extension`,
//! alias `molten::extension`).
//!
//! The host is receipt-first: install does not grant runtime authority, activation requires
//! separate permission and executor evidence, and hostcalls are admitted only through declared
//! refs. Manifest admission, every receipt's record and parser, contract negotiation and
//! compatibility, the boundary schemas, the lifecycle state machine, and summaries live in the
//! `no_std` kernel `molten_catalog_upgrades_core::extension`, re-exported here: builders take and
//! return kernel `PackedValue`s, and every receipt's `value` is one. This shell keeps the registry
//! check behind install, the fixture that installs and imports artifacts, and `IOValue` entry
//! points for parsers and summaries, which convert kernel denials with `Failure::from_kernel`.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

mod readers;
mod rehearsal;
mod setup;
mod stages;

#[cfg(test)]
mod tests;

mod reader_stage_a {
    pub use molten_catalog_upgrades_core::extension::*;

    pub use super::readers::classify_plugin_reference_value;
    pub use super::readers::parse_plugin_capability_grant;
    pub use super::readers::parse_plugin_extension_compatibility_receipt;
    pub use super::readers::parse_plugin_extension_contract;
    pub use super::readers::parse_plugin_health_receipt;
    pub use super::readers::parse_plugin_hostcall_receipt;
    pub use super::readers::parse_plugin_install_receipt;
}

mod reader_stage_b {
    pub use super::reader_stage_a::*;
    pub use super::readers::parse_plugin_lifecycle_receipt;
    pub use super::readers::parse_plugin_manifest;
    pub use super::readers::parse_plugin_negotiation_receipt;
    pub use super::readers::parse_plugin_permission_receipt;
    pub use super::readers::parse_plugin_removal_receipt;
    pub use super::readers::parse_plugin_upgrade_receipt;
    pub use super::readers::plugin_summary;
}

pub use self::reader_stage_b::*;
pub use self::rehearsal::PluginFixtureRun;
pub use self::rehearsal::minimal_plugin_fixture;
pub use self::setup::install_plugin;

/// Compatibility name of [`PluginContract`], the parsed extension contract.
pub type PluginExtensionContract = PluginContract;
/// Compatibility name of [`PluginContractInput`].
pub type PluginExtensionContractInput<'a> = PluginContractInput<'a>;
/// Compatibility name of [`PluginCompatibilityInput`].
pub type PluginExtensionCompatibilityInput<'a> = PluginCompatibilityInput<'a>;
/// Compatibility name of [`PluginCompatibilityReceipt`].
pub type PluginExtensionCompatibilityReceipt = PluginCompatibilityReceipt;

/// Compatibility name of [`plugin_contract_value`].
pub fn plugin_extension_contract_value(input: &PluginContractInput<'_>) -> crate::failures::Result<PackedValue> {
    plugin_contract_value(input).map_err(crate::failures::Failure::from_kernel)
}

/// Compatibility name of [`plugin_compatibility_receipt_value`].
pub fn plugin_extension_compatibility_receipt_value(
    input: &PluginCompatibilityInput<'_>,
) -> crate::failures::Result<PackedValue> {
    plugin_compatibility_receipt_value(input).map_err(crate::failures::Failure::from_kernel)
}

type PackedValue = molten_preserves_core::model::PackedValue;

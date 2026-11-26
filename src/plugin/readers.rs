//! `IOValue` entry points of the kernel parsers and summary, for callers that read plugin artifacts
//! from text or the ledger.

use molten_catalog_upgrades_core::*;

use crate::error::*;

type IoValue = preserves::IOValue;

/// Parses the kernel value of `value` with `parse`, keeping the denial's class and message.
fn read<T>(
    value: &IoValue,
    parse: fn(&molten_preserves_core::model::PackedValue) -> molten_catalog_upgrades_core::failure::Result<T>,
) -> Result<T> {
    parse(&crate::preserves_rail::packed_from_iovalue(value)?).map_err(Failure::from_kernel)
}

pub fn parse_plugin_manifest(value: &IoValue) -> Result<plugin::PluginManifest> {
    read(value, plugin::parse_plugin_manifest)
}

pub fn parse_plugin_install_receipt(value: &IoValue) -> Result<plugin::PluginInstallReceipt> {
    read(value, plugin::parse_plugin_install_receipt)
}

pub fn parse_plugin_permission_receipt(value: &IoValue) -> Result<plugin::PluginPermissionReceipt> {
    read(value, plugin::parse_plugin_permission_receipt)
}

pub fn parse_plugin_capability_grant(value: &IoValue) -> Result<plugin::PluginCapabilityGrant> {
    read(value, plugin::parse_plugin_capability_grant)
}

pub fn parse_plugin_lifecycle_receipt(value: &IoValue) -> Result<plugin::PluginLifecycleReceipt> {
    read(value, plugin::parse_plugin_lifecycle_receipt)
}

pub fn parse_plugin_hostcall_receipt(value: &IoValue) -> Result<plugin::PluginHostcallReceipt> {
    read(value, plugin::parse_plugin_hostcall_receipt)
}

pub fn parse_plugin_health_receipt(value: &IoValue) -> Result<plugin::PluginHealthReceipt> {
    read(value, plugin::parse_plugin_health_receipt)
}

pub fn parse_plugin_removal_receipt(value: &IoValue) -> Result<plugin::PluginRemovalReceipt> {
    read(value, plugin::parse_plugin_removal_receipt)
}

pub fn parse_plugin_upgrade_receipt(value: &IoValue) -> Result<plugin::PluginUpgradeReceipt> {
    read(value, plugin::parse_plugin_upgrade_receipt)
}

/// Compatibility name of the kernel's `parse_plugin_contract`.
pub fn parse_plugin_extension_contract(value: &IoValue) -> Result<plugin::PluginContract> {
    read(value, plugin::parse_plugin_contract)
}

pub fn parse_plugin_negotiation_receipt(value: &IoValue) -> Result<plugin::PluginNegotiationReceipt> {
    read(value, plugin::parse_plugin_negotiation_receipt)
}

/// Compatibility name of the kernel's `parse_plugin_compatibility_receipt`.
pub fn parse_plugin_extension_compatibility_receipt(value: &IoValue) -> Result<plugin::PluginCompatibilityReceipt> {
    read(value, plugin::parse_plugin_compatibility_receipt)
}

/// The one-line operator summary of a plugin host artifact.
pub fn plugin_summary(value: &IoValue) -> Result<String> {
    read(value, plugin::plugin_summary)
}

/// Whether `value` is a capability grant.
pub fn classify_plugin_reference_value(value: &IoValue) -> plugin::PluginReferenceRole {
    crate::preserves_rail::packed_from_iovalue(value).map_or(plugin::PluginReferenceRole::OtherArtifact, |packed| {
        plugin::classify_plugin_reference_value(&packed)
    })
}

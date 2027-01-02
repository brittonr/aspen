//! `IOValue` entry points of the kernel parsers and summary, for callers that read plugin artifacts
//! from text or the ledger.

use molten_catalog_upgrades_core::*;

use crate::failures::*;

type IoValue = preserves::IOValue;

/// Parses the kernel value of `value` with `parse`, keeping the denial's class and message.
fn read<T>(
    value: &IoValue,
    parse: fn(&molten_preserves_core::model::PackedValue) -> molten_catalog_upgrades_core::failure::Result<T>,
) -> Result<T> {
    parse(&crate::codec::packed_from_iovalue(value)?).map_err(Failure::from_kernel)
}

mod core_decoders {
    use super::*;

    pub fn parse_plugin_manifest(value: &IoValue) -> Result<extension::PluginManifest> {
        read(value, extension::parse_plugin_manifest)
    }

    pub fn parse_plugin_install_receipt(value: &IoValue) -> Result<extension::PluginInstallReceipt> {
        read(value, extension::parse_plugin_install_receipt)
    }

    pub fn parse_plugin_permission_receipt(value: &IoValue) -> Result<extension::PluginPermissionReceipt> {
        read(value, extension::parse_plugin_permission_receipt)
    }

    pub fn parse_plugin_capability_grant(value: &IoValue) -> Result<extension::PluginCapabilityGrant> {
        read(value, extension::parse_plugin_capability_grant)
    }

    pub fn parse_plugin_lifecycle_receipt(value: &IoValue) -> Result<extension::PluginLifecycleReceipt> {
        read(value, extension::parse_plugin_lifecycle_receipt)
    }

    pub fn parse_plugin_hostcall_receipt(value: &IoValue) -> Result<extension::PluginHostcallReceipt> {
        read(value, extension::parse_plugin_hostcall_receipt)
    }

    pub fn parse_plugin_health_receipt(value: &IoValue) -> Result<extension::PluginHealthReceipt> {
        read(value, extension::parse_plugin_health_receipt)
    }
}

mod extra_decoders {
    use super::*;

    pub fn parse_plugin_removal_receipt(value: &IoValue) -> Result<extension::PluginRemovalReceipt> {
        read(value, extension::parse_plugin_removal_receipt)
    }

    pub fn parse_plugin_upgrade_receipt(value: &IoValue) -> Result<extension::PluginUpgradeReceipt> {
        read(value, extension::parse_plugin_upgrade_receipt)
    }

    /// Compatibility name of the kernel's `parse_plugin_contract`.
    pub fn parse_plugin_extension_contract(value: &IoValue) -> Result<extension::PluginContract> {
        read(value, extension::parse_plugin_contract)
    }

    pub fn parse_plugin_negotiation_receipt(value: &IoValue) -> Result<extension::PluginNegotiationReceipt> {
        read(value, extension::parse_plugin_negotiation_receipt)
    }

    /// Compatibility name of the kernel's `parse_plugin_compatibility_receipt`.
    pub fn parse_plugin_extension_compatibility_receipt(
        value: &IoValue,
    ) -> Result<extension::PluginCompatibilityReceipt> {
        read(value, extension::parse_plugin_compatibility_receipt)
    }

    /// The one-line operator summary of a plugin host artifact.
    pub fn plugin_summary(value: &IoValue) -> Result<String> {
        read(value, extension::plugin_summary)
    }

    /// Whether `value` is a capability grant.
    pub fn classify_plugin_reference_value(value: &IoValue) -> extension::PluginReferenceRole {
        crate::codec::packed_from_iovalue(value).map_or(extension::PluginReferenceRole::OtherArtifact, |packed| {
            extension::classify_plugin_reference_value(&packed)
        })
    }
}

pub use self::core_decoders::*;
pub use self::extra_decoders::*;

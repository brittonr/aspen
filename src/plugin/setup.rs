//! Install: the registry check behind the kernel install receipt.

use molten_catalog_upgrades_core::*;

use crate::failures::*;

/// Records an install of `manifest_value`: it passes only when the manifest's artifact is in the
/// registry at `registry_root`, and loads no code.
pub fn install_plugin(
    registry_root: &std::path::Path,
    manifest_value: &preserves::IOValue,
) -> Result<extension::PluginInstallReceipt> {
    let manifest = super::readers::parse_plugin_manifest(manifest_value)?;
    install_manifest(registry_root, &manifest)
}

/// The install receipt of a parsed manifest.
pub(super) fn install_manifest(
    registry_root: &std::path::Path,
    manifest: &extension::PluginManifest,
) -> Result<extension::PluginInstallReceipt> {
    let has_artifact = crate::objects::read_artifact(registry_root, &manifest.artifact_ref).is_ok();
    let value = extension::plugin_install_receipt_value(&extension::PluginInstallInput { manifest, has_artifact })
        .map_err(Failure::from_kernel)?;
    extension::parse_plugin_install_receipt(&value).map_err(Failure::from_kernel)
}

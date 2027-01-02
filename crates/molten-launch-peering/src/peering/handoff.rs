//! Peer handoff bundle facade over the kernel's handoff verification.

pub use molten_catalog_upgrades_core::peering::BundleDenialRequest;
pub use molten_catalog_upgrades_core::peering::PeerBundle;
pub use molten_catalog_upgrades_core::peering::PeerMember;
pub use molten_catalog_upgrades_core::peering::PeerVerifyInput;

pub type TransferReceipt = molten_catalog_upgrades_core::peering::TransferReceipt<preserves::IOValue>;

pub fn peer_bundle_value(bundle: &PeerBundle) -> molten_node_host::error::Result<preserves::IOValue> {
    super::shell_value(molten_catalog_upgrades_core::peering::peer_bundle_value(bundle))
}

pub fn verify_peer(input: &PeerVerifyInput) -> molten_node_host::error::Result<TransferReceipt> {
    molten_catalog_upgrades_core::peering::verify_peer(input)?.try_map_value(super::shell_value)
}

pub fn as_authority_denial(request: BundleDenialRequest<'_>) -> molten_node_host::error::Result<TransferReceipt> {
    molten_catalog_upgrades_core::peering::as_authority_denial(request)?.try_map_value(super::shell_value)
}

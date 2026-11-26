//! Peer handoff bundle facade over the kernel's handoff verification.

pub use molten_catalog_upgrades_core::peer::PeerBundle;
pub use molten_catalog_upgrades_core::peer::PeerMember;
pub use molten_catalog_upgrades_core::peer::PeerVerifyInput;

pub type TransferReceipt = molten_catalog_upgrades_core::peer::TransferReceipt<preserves::IOValue>;

pub fn peer_bundle_value(bundle: &PeerBundle) -> crate::error::Result<preserves::IOValue> {
    super::shell_value(molten_catalog_upgrades_core::peer::peer_bundle_value(bundle))
}

pub fn verify_peer(input: &PeerVerifyInput) -> crate::error::Result<TransferReceipt> {
    molten_catalog_upgrades_core::peer::verify_peer(input)?.try_map_value(super::shell_value)
}

pub fn as_authority_denial(bundle_ref: &str, operation: &str) -> crate::error::Result<TransferReceipt> {
    molten_catalog_upgrades_core::peer::as_authority_denial(bundle_ref, operation)?.try_map_value(super::shell_value)
}

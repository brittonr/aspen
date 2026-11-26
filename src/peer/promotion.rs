//! Peer role promotion facade over the kernel's promotion preflight.

pub use molten_catalog_upgrades_core::peer::PeerRequest;

pub type PeerReceipt = molten_catalog_upgrades_core::peer::PeerReceipt<preserves::IOValue>;

pub fn preflight_peer(input: &PeerRequest) -> crate::error::Result<PeerReceipt> {
    molten_catalog_upgrades_core::peer::preflight_peer(input)?.try_map_value(super::shell_value)
}

pub fn demote_peer(input: &PeerRequest, retained_roles: Vec<String>) -> crate::error::Result<PeerReceipt> {
    molten_catalog_upgrades_core::peer::demote_peer(input, retained_roles)?.try_map_value(super::shell_value)
}

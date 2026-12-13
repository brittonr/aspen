//! Peer role promotion facade over the kernel's promotion preflight.

pub use molten_catalog_upgrades_core::peering::PeerRequest;

pub type PeerReceipt = molten_catalog_upgrades_core::peering::PeerReceipt<preserves::IOValue>;

pub fn preflight_peer(input: &PeerRequest) -> molten_node_host::error::Result<PeerReceipt> {
    molten_catalog_upgrades_core::peering::preflight_peer(input)?.try_map_value(super::shell_value)
}

pub fn demote_peer(input: &PeerRequest, retained_roles: Vec<String>) -> molten_node_host::error::Result<PeerReceipt> {
    molten_catalog_upgrades_core::peering::demote_peer(input, retained_roles)?.try_map_value(super::shell_value)
}

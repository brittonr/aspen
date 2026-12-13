//! Peer bootstrap facade: the `molten-catalog-upgrades-core` peer kernel over `IOValue`.
//!
//! Negotiation, session transitions, handoff, promotion, and subscription decisions and their
//! canonical values live in `molten_catalog_upgrades_core::peering`; this shell converts the values
//! callers exchange between `IOValue` and the kernel's `PackedValue`.

pub mod handoff;
pub mod promotion;
pub mod session;
pub mod subscriber;

#[cfg(test)]
mod tests;

pub use handoff::*;
pub use molten_catalog_upgrades_core::peering::BootstrapInput;
pub use molten_catalog_upgrades_core::peering::CapabilityOffer;
pub use molten_catalog_upgrades_core::peering::FeatureVector;
pub use molten_catalog_upgrades_core::peering::HandshakeValueInput;
pub use molten_catalog_upgrades_core::peering::JoinRequest;
pub use molten_catalog_upgrades_core::peering::NegotiationPolicy;
pub use molten_catalog_upgrades_core::peering::ReceiptValueInput;
pub use molten_catalog_upgrades_core::peering::ResourceLimits;
pub use promotion::*;
pub use session::*;
pub use subscriber::*;

type IoValue = preserves::IOValue;
type PackedValue = molten_preserves_core::model::PackedValue;

pub type HandshakeRecord = molten_catalog_upgrades_core::peering::HandshakeRecord<IoValue>;
pub type PeerAgreement = molten_catalog_upgrades_core::peering::PeerAgreement<IoValue>;

pub fn bootstrap_input_value(input: &BootstrapInput) -> molten_node_host::error::Result<IoValue> {
    shell_value(molten_catalog_upgrades_core::peering::bootstrap_input_value(input)?)
}

pub fn handshake_value(input: &HandshakeValueInput<'_>) -> molten_node_host::error::Result<IoValue> {
    shell_value(molten_catalog_upgrades_core::peering::handshake_value(input)?)
}

/// Parses a handshake in the kernel; the record keeps the caller's `IOValue`.
pub fn parse_handshake(value: &IoValue) -> molten_node_host::error::Result<HandshakeRecord> {
    let handshake = molten_catalog_upgrades_core::peering::parse_handshake(&packed(value)?)?;
    let Ok(handshake) = handshake.try_map_value(|_| Ok::<_, core::convert::Infallible>(value.clone()));
    Ok(handshake)
}

pub fn negotiate_peers(
    local_value: &IoValue,
    remote_value: &IoValue,
    policy: &NegotiationPolicy,
) -> molten_node_host::error::Result<PeerAgreement> {
    let agreement =
        molten_catalog_upgrades_core::peering::negotiate_peers(&packed(local_value)?, &packed(remote_value)?, policy)?;
    agreement.try_map_value(shell_value)
}

pub fn bootstrap_receipt_value(input: &ReceiptValueInput<'_>) -> molten_node_host::error::Result<IoValue> {
    shell_value(molten_catalog_upgrades_core::peering::bootstrap_receipt_value(input))
}

fn packed(value: &IoValue) -> molten_node_host::error::Result<PackedValue> {
    molten_preserves_shell::packed_from_iovalue(value)
}

/// The `IOValue` of a kernel-built value, for callers that take `IOValue`.
fn shell_value(value: PackedValue) -> molten_node_host::error::Result<IoValue> {
    molten_preserves_shell::iovalue_from_packed(&value)
}

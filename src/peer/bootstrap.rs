//! Peer bootstrap facade: the `molten-catalog-upgrades-core` peer kernel over `IOValue`.
//!
//! Negotiation, session transitions, handoff, promotion, and subscription decisions and their
//! canonical values live in `molten_catalog_upgrades_core::peer`; this shell converts the values
//! callers exchange between `IOValue` and the kernel's `PackedValue`.

pub mod handoff;
pub mod promotion;
pub mod session;
pub mod subscriber;

#[cfg(test)]
mod tests;

pub use handoff::*;
pub use molten_catalog_upgrades_core::peer::BootstrapInput;
pub use molten_catalog_upgrades_core::peer::CapabilityOffer;
pub use molten_catalog_upgrades_core::peer::FeatureVector;
pub use molten_catalog_upgrades_core::peer::HandshakeValueInput;
pub use molten_catalog_upgrades_core::peer::JoinRequest;
pub use molten_catalog_upgrades_core::peer::NegotiationPolicy;
pub use molten_catalog_upgrades_core::peer::ReceiptValueInput;
pub use molten_catalog_upgrades_core::peer::ResourceLimits;
pub use promotion::*;
pub use session::*;
pub use subscriber::*;

type IoValue = preserves::IOValue;
type PackedValue = molten_preserves_core::model::PackedValue;

pub type HandshakeRecord = molten_catalog_upgrades_core::peer::HandshakeRecord<IoValue>;
pub type PeerAgreement = molten_catalog_upgrades_core::peer::PeerAgreement<IoValue>;

pub fn bootstrap_input_value(input: &BootstrapInput) -> crate::error::Result<IoValue> {
    shell_value(molten_catalog_upgrades_core::peer::bootstrap_input_value(input)?)
}

pub fn handshake_value(input: &HandshakeValueInput<'_>) -> crate::error::Result<IoValue> {
    shell_value(molten_catalog_upgrades_core::peer::handshake_value(input)?)
}

/// Parses a handshake in the kernel; the record keeps the caller's `IOValue`.
pub fn parse_handshake(value: &IoValue) -> crate::error::Result<HandshakeRecord> {
    let handshake = molten_catalog_upgrades_core::peer::parse_handshake(&packed(value)?)?;
    let Ok(handshake) = handshake.try_map_value(|_| Ok::<_, core::convert::Infallible>(value.clone()));
    Ok(handshake)
}

pub fn negotiate_peers(
    local_value: &IoValue,
    remote_value: &IoValue,
    policy: &NegotiationPolicy,
) -> crate::error::Result<PeerAgreement> {
    let agreement =
        molten_catalog_upgrades_core::peer::negotiate_peers(&packed(local_value)?, &packed(remote_value)?, policy)?;
    agreement.try_map_value(shell_value)
}

pub fn bootstrap_receipt_value(input: &ReceiptValueInput<'_>) -> crate::error::Result<IoValue> {
    shell_value(molten_catalog_upgrades_core::peer::bootstrap_receipt_value(input))
}

fn packed(value: &IoValue) -> crate::error::Result<PackedValue> {
    crate::preserves_rail::packed_from_iovalue(value)
}

/// The `IOValue` of a kernel-built value, for callers that take `IOValue`.
fn shell_value(value: PackedValue) -> crate::error::Result<IoValue> {
    crate::preserves_rail::iovalue_from_packed(&value)
}

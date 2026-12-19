//! Typed errors for the unified fleet `WorldHead` Prolly-Tree state plane.

use core::fmt;

use molten_core::prolly_map::ProllyIssue;
use molten_core::world_head::WorldHeadReferenceError;

/// Unified error type for fleet world state, delta sync, promotion, policy, and codec operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FleetWorldError {
    /// Invalid canonical `blake3:<64-hex>` digest string or forbidden all-zero digest.
    InvalidDigest { field: &'static str, detail: String },
    /// Domain-separated `content-identity-core` hashing error.
    IdentityError(String),
    /// Invalid `WorldBranchId` from `molten-core::world_head`.
    InvalidBranchId(WorldHeadReferenceError),
    /// Invalid namespace key, host name, claim id, or record field.
    InvalidNamespaceKey { key: String, detail: String },
    /// Canonical record encoding/decoding failure or value size limit exceeded.
    CodecError(String),
    /// Tailscale CGNAT (`100.64.0.0/10`) address explicitly rejected on direct LAN peer plane.
    TailscaleCgnatForbidden(String),
    /// Non-RFC1918 IPv4 address rejected on direct LAN peer plane.
    NonRfc1918LanIpv4(String),
    /// Invalid 64-hex Ed25519 EndpointId or public key.
    InvalidEndpointId { field: &'static str, detail: String },
    /// Vault catalog root contained forbidden plaintext or non-digest payload.
    VaultPlaintextForbidden(String),
    /// Underlying `molten-core::prolly_map` validation, build, edit, or diff failure.
    Prolly(Vec<ProllyIssue>),
    /// Delta sync verification failure.
    DeltaVerificationFailed(String),
    /// Proof-gated `WorldPromotion` rejection.
    PromotionDenied { code: &'static str, detail: String },
    /// Claim lifecycle or fencing-token conflict.
    ClaimRejected { code: &'static str, detail: String },
    /// Cryptographic witness signature or quorum verification failure.
    WitnessVerificationFailed(String),
    /// Monotonic epoch violation or overflow.
    EpochViolation {
        current: u64,
        candidate: u64,
        detail: String,
    },
}

impl fmt::Display for FleetWorldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDigest { field, detail } => write!(f, "invalid digest in {field}: {detail}"),
            Self::IdentityError(detail) => write!(f, "content identity error: {detail}"),
            Self::InvalidBranchId(err) => write!(f, "invalid world branch id: {err}"),
            Self::InvalidNamespaceKey { key, detail } => write!(f, "invalid namespace key `{key}`: {detail}"),
            Self::CodecError(detail) => write!(f, "canonical codec error: {detail}"),
            Self::TailscaleCgnatForbidden(ip) => {
                write!(f, "Tailscale CGNAT address `{ip}` (100.64.0.0/10) is forbidden on direct LAN plane")
            }
            Self::NonRfc1918LanIpv4(ip) => {
                write!(f, "non-RFC1918 address `{ip}` is forbidden on direct LAN plane")
            }
            Self::InvalidEndpointId { field, detail } => write!(f, "invalid Ed25519 endpoint id `{field}`: {detail}"),
            Self::VaultPlaintextForbidden(detail) => write!(f, "vault plaintext forbidden: {detail}"),
            Self::Prolly(issues) => write!(f, "prolly-map error: {issues:?}"),
            Self::DeltaVerificationFailed(detail) => write!(f, "world delta verification failed: {detail}"),
            Self::PromotionDenied { code, detail } => write!(f, "world promotion denied [{code}]: {detail}"),
            Self::ClaimRejected { code, detail } => write!(f, "fleet claim rejected [{code}]: {detail}"),
            Self::WitnessVerificationFailed(detail) => write!(f, "witness verification failed: {detail}"),
            Self::EpochViolation {
                current,
                candidate,
                detail,
            } => write!(f, "epoch violation (current={current}, candidate={candidate}): {detail}"),
        }
    }
}

impl core::error::Error for FleetWorldError {}

impl From<Vec<ProllyIssue>> for FleetWorldError {
    fn from(issues: Vec<ProllyIssue>) -> Self {
        Self::Prolly(issues)
    }
}

impl From<WorldHeadReferenceError> for FleetWorldError {
    fn from(err: WorldHeadReferenceError) -> Self {
        Self::InvalidBranchId(err)
    }
}

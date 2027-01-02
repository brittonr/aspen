//! Canonical wire frames and Ed25519 anti-entropy digest signing for
//! [`super::FederatedDataspaceShell`].
// r[impl molten.remote_dataspace.live_federated_mesh_sync]

use super::align::*;

/// Hard frame size ceiling for federated dataspace gossip and anti-entropy messages.
pub const MAX_FEDERATED_FRAME_BYTES: usize = 32_768;

/// Explicit bounded Preserves decode ceilings for untrusted federated wire values.
pub(super) const FEDERATED_VALUE_DECODE_LIMITS: molten_preserves_core::reader::DecodeLimits =
    molten_preserves_core::reader::DecodeLimits {
        max_bytes: MAX_FEDERATED_FRAME_BYTES as u64,
        max_depth: 64,
        max_nodes: 2_048,
        max_container_items: 256,
    };

/// Typed errors returned by [`super::FederatedDataspaceShell`] and its gossip/hint drivers.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum FederatedShellError {
    Core(molten_dataspace_core::federated::FederatedError),
    FrameTooLarge { actual: usize, max: usize },
    FrameCodec(String),
    UnknownPeerKey { peer_node: String },
    MissingPeerGrant { peer_node: String },
    InvalidSignature { origin_node: String },
    PlaintextAddressForbidden { detail: String },
    HintScopeDenied(String),
}

impl std::fmt::Display for FederatedShellError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Core(err) => write!(f, "federated dataspace core error: {err}"),
            Self::FrameTooLarge { actual, max } => {
                write!(f, "federated gossip frame size {actual} exceeds maximum {max}")
            }
            Self::FrameCodec(detail) => write!(f, "federated gossip frame codec error: {detail}"),
            Self::UnknownPeerKey { peer_node } => write!(f, "unknown signing key for peer `{peer_node}`"),
            Self::MissingPeerGrant { peer_node } => write!(f, "no active capability grant for peer `{peer_node}`"),
            Self::InvalidSignature { origin_node } => {
                write!(f, "invalid Ed25519 anti-entropy signature from `{origin_node}`")
            }
            Self::PlaintextAddressForbidden { detail } => {
                write!(f, "plaintext address or relay URL forbidden in gossip plane: {detail}")
            }
            Self::HintScopeDenied(detail) => write!(f, "scoped address hint denied: {detail}"),
        }
    }
}

impl std::error::Error for FederatedShellError {}

impl From<molten_dataspace_core::federated::FederatedError> for FederatedShellError {
    fn from(err: molten_dataspace_core::federated::FederatedError) -> Self {
        Self::Core(err)
    }
}

/// Wire encoding of a [`FederatedAssertion`] using canonical packed Preserves value bytes.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireAssertion {
    pub origin_node: String,
    pub facet_id: String,
    pub lease_epoch: u64,
    pub lease_expires_tick: u64,
    pub capability_id: Option<String>,
    pub value_canonical_bytes: Vec<u8>,
}

impl WireAssertion {
    pub fn from_core(assertion: &molten_dataspace_core::federated::FederatedAssertion) -> Self {
        Self {
            origin_node: assertion.origin_node.clone(),
            facet_id: assertion.facet_id.clone(),
            lease_epoch: assertion.lease_epoch,
            lease_expires_tick: assertion.lease_expires_tick,
            capability_id: assertion.capability_id.clone(),
            value_canonical_bytes: assertion.value.canonical_bytes().to_vec(),
        }
    }

    pub fn into_core(self) -> Result<molten_dataspace_core::federated::FederatedAssertion, FederatedShellError> {
        let packed = molten_preserves_core::reader::decode_canonical(
            &self.value_canonical_bytes,
            &FEDERATED_VALUE_DECODE_LIMITS,
        )
        .map_err(|err| FederatedShellError::FrameCodec(format!("invalid canonical assertion value: {err}")))?;
        Ok(molten_dataspace_core::federated::FederatedAssertion {
            origin_node: self.origin_node,
            facet_id: self.facet_id,
            lease_epoch: self.lease_epoch,
            lease_expires_tick: self.lease_expires_tick,
            capability_id: self.capability_id,
            value: molten_dataspace_core::datum::RuntimeValue::new(packed),
        })
    }
}

/// Wire encoding of a [`RevocationTombstone`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireTombstone {
    pub subject_kind: String,
    pub subject_primary: String,
    pub subject_secondary: Option<String>,
    pub revocation_epoch: u64,
    pub revoked_by_node: String,
    pub revoked_at_tick: u64,
    pub reason: String,
}

impl WireTombstone {
    pub fn from_core(tomb: &molten_dataspace_core::federated::RevocationTombstone) -> Self {
        let (subject_kind, subject_primary, subject_secondary) = match &tomb.subject {
            molten_dataspace_core::federated::RevocationSubject::ValueRef(v) => {
                ("value-ref".to_owned(), v.clone(), None)
            }
            molten_dataspace_core::federated::RevocationSubject::Capability(c) => {
                ("capability".to_owned(), c.clone(), None)
            }
            molten_dataspace_core::federated::RevocationSubject::PeerFacet { origin_node, facet_id } => {
                ("peer-facet".to_owned(), origin_node.clone(), Some(facet_id.clone()))
            }
        };
        debug_assert!(matches!(subject_kind.as_str(), "value-ref" | "capability" | "peer-facet"));
        debug_assert_eq!(subject_kind == "peer-facet", subject_secondary.is_some());
        Self {
            subject_kind,
            subject_primary,
            subject_secondary,
            revocation_epoch: tomb.revocation_epoch,
            revoked_by_node: tomb.revoked_by_node.clone(),
            revoked_at_tick: tomb.revoked_at_tick,
            reason: tomb.reason.clone(),
        }
    }

    pub fn into_core(self) -> Result<molten_dataspace_core::federated::RevocationTombstone, FederatedShellError> {
        let subject = match self.subject_kind.as_str() {
            "value-ref" => molten_dataspace_core::federated::RevocationSubject::ValueRef(self.subject_primary),
            "capability" => molten_dataspace_core::federated::RevocationSubject::Capability(self.subject_primary),
            "peer-facet" => molten_dataspace_core::federated::RevocationSubject::PeerFacet {
                origin_node: self.subject_primary,
                facet_id: self
                    .subject_secondary
                    .ok_or_else(|| FederatedShellError::FrameCodec("peer-facet tombstone missing facet_id".into()))?,
            },
            other => {
                return Err(FederatedShellError::FrameCodec(format!("unknown tombstone subject kind `{other}`")));
            }
        };
        debug_assert!(matches!(self.subject_kind.as_str(), "value-ref" | "capability" | "peer-facet"));
        debug_assert!(!self.revoked_by_node.is_empty());
        Ok(molten_dataspace_core::federated::RevocationTombstone {
            subject,
            revocation_epoch: self.revocation_epoch,
            revoked_by_node: self.revoked_by_node,
            revoked_at_tick: self.revoked_at_tick,
            reason: self.reason,
        })
    }
}

/// Wire encoding of one per-facet generation fence.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WireFacetFence {
    pub origin_node: String,
    pub facet_id: String,
    pub active_generation: u64,
    pub fenced_through_generation: Option<u64>,
}

/// Wire frame carried inside Aspen-scoped `/iroh-gossip/1` PlumTree broadcasts and direct
/// anti-entropy catch-up exchanges. Strictly contains zero plaintext IP or relay URL fields.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[octet::sealed_enum]
pub enum FederatedGossipFrame {
    Assert(WireAssertion),
    Retract {
        origin_node: String,
        facet_id: String,
        value_canonical_bytes: Vec<u8>,
    },
    Revoke(WireTombstone),
    Digest(WireSignedDigest),
    RangeProbe {
        sender_node: String,
        summary: Box<WireRangeSummary>,
        depth: usize,
    },
    RangeSplit {
        sender_node: String,
        left: Box<WireRangeSummary>,
        right: Box<WireRangeSummary>,
        depth: usize,
    },
    RangeDelta {
        sender_node: String,
        tombstones: Vec<WireTombstone>,
        facet_fences: Vec<WireFacetFence>,
        peer_retracted_epochs: Vec<(String, u64)>,
        assertions: Vec<WireAssertion>,
    },
}

/// Signs an [`AntiEntropyDigest`] using the node's Ed25519 [`iroh::SecretKey`].
pub fn sign_digest(
    secret_key: &iroh::SecretKey,
    digest: molten_dataspace_core::federated::AntiEntropyDigest,
) -> molten_dataspace_core::federated::SignedAntiEntropyDigest {
    let payload = digest.canonical_signing_bytes();
    let signature = secret_key.sign(&payload);
    molten_dataspace_core::federated::SignedAntiEntropyDigest {
        digest,
        signer_key_id: secret_key.public().to_string(),
        signature: signature.to_bytes().to_vec(),
    }
}

/// Verifies a [`SignedAntiEntropyDigest`] against `expected_key` via Ed25519 signature validation.
pub fn verify_signed_digest(
    signed: &molten_dataspace_core::federated::SignedAntiEntropyDigest,
    expected_key: &iroh::PublicKey,
) -> Result<(), FederatedShellError> {
    let expected_key_id = expected_key.to_string();
    signed
        .verify_with(|signer_key_id, payload, sig_bytes| {
            if signer_key_id != expected_key_id {
                return false;
            }
            let Ok(sig_array) = <[u8; 64]>::try_from(sig_bytes) else {
                return false;
            };
            let signature = iroh::Signature::from_bytes(&sig_array);
            expected_key.verify(payload, &signature).is_ok()
        })
        .map_err(|_| FederatedShellError::InvalidSignature {
            origin_node: signed.digest.origin_node.clone(),
        })
}

/// Encodes a [`FederatedGossipFrame`] within [`MAX_FEDERATED_FRAME_BYTES`].
pub fn encode_frame(frame: &FederatedGossipFrame) -> Result<Vec<u8>, FederatedShellError> {
    let bytes =
        serde_json::to_vec(frame).map_err(|err| FederatedShellError::FrameCodec(format!("encode failed: {err}")))?;
    if bytes.len() > MAX_FEDERATED_FRAME_BYTES {
        return Err(FederatedShellError::FrameTooLarge {
            actual: bytes.len(),
            max: MAX_FEDERATED_FRAME_BYTES,
        });
    }
    Ok(bytes)
}

/// Decodes a [`FederatedGossipFrame`] while enforcing [`MAX_FEDERATED_FRAME_BYTES`].
pub fn decode_frame(bytes: &[u8]) -> Result<FederatedGossipFrame, FederatedShellError> {
    if bytes.len() > MAX_FEDERATED_FRAME_BYTES {
        return Err(FederatedShellError::FrameTooLarge {
            actual: bytes.len(),
            max: MAX_FEDERATED_FRAME_BYTES,
        });
    }
    serde_json::from_slice(bytes).map_err(|err| FederatedShellError::FrameCodec(format!("decode failed: {err}")))
}

pub(super) fn fence_to_wire(
    key: &(String, String),
    fence: molten_dataspace_core::federated::FacetSessionFence,
) -> WireFacetFence {
    WireFacetFence {
        origin_node: key.0.clone(),
        facet_id: key.1.clone(),
        active_generation: fence.active_generation,
        fenced_through_generation: fence.fenced_through_generation,
    }
}

pub(super) fn fence_from_wire(
    wire: WireFacetFence,
) -> ((String, String), molten_dataspace_core::federated::FacetSessionFence) {
    ((wire.origin_node, wire.facet_id), molten_dataspace_core::federated::FacetSessionFence {
        active_generation: wire.active_generation,
        fenced_through_generation: wire.fenced_through_generation,
    })
}

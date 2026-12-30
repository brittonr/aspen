//! Wire handshake exchange records, verified secret containers, and cryptographic/storage ports.

pub use molten_core::fabric_transport::VerifiedHybridPqSignatures;

/// Wire handshake material exchanged between two `IrohPeerMesh` (`molten/mesh-pool/2`) peers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HybridPqPeerWireExchange {
    pub offered_suite_id: String,
    pub protocol_alpn: String,
    pub protocol_version: u32,
    pub initiator_endpoint_id: String,
    pub responder_endpoint_id: String,
    pub initiator_x25519_public_key: Vec<u8>,
    pub responder_x25519_public_key: Vec<u8>,
    pub ml_kem_1024_ciphertext: Vec<u8>,
    pub ml_dsa_87_peer_signature: Vec<u8>,
    pub lms_hss_root_anchor_id: String,
    pub lms_hss_root_signature: Vec<u8>,
    pub lms_hss_leaf_index: u64,
    pub lms_hss_max_leaves: u64,
    pub remote_claimed_transcript_ref: String,
}

/// Externally verified cryptographic outputs supplied by an admitted `.npkg v3` crypto provider.
///
/// Signature verification failures MUST return `Err(HybridPqIssue)` directly from
/// [`HybridPqCryptoPort::decapsulate_and_verify`]. Callers cannot forge `verified_signatures`
/// without going through [`molten_core::fabric_transport::verify_hybrid_pq_signatures`]:
///
/// ```compile_fail,E0451
/// use molten_fabric_crypto_identity::hybrid_pq::{
///     RedactedSessionKey32, VerifiedHybridPqSecrets, VerifiedHybridPqSignatures,
/// };
///
/// let _forged = VerifiedHybridPqSecrets {
///     x25519_shared_secret: RedactedSessionKey32::from_bytes([1_u8; 32]),
///     ml_kem_1024_shared_secret: RedactedSessionKey32::from_bytes([2_u8; 32]),
///     verified_signatures: VerifiedHybridPqSignatures {
///         ml_dsa_87_signature_bytes: 4_627,
///         lms_hss_signature_bytes: 2_048,
///         ml_dsa_87_sig_digest_ref: String::new(),
///         lms_hss_sig_digest_ref: String::new(),
///         transcript_ref: String::new(),
///         bundle_proof_ref: String::new(),
///         _private: (),
///     },
/// };
/// ```
pub struct VerifiedHybridPqSecrets {
    pub x25519_shared_secret: super::intake::RedactedSessionKey32,
    pub ml_kem_1024_shared_secret: super::intake::RedactedSessionKey32,
    pub verified_signatures: VerifiedHybridPqSignatures,
}

/// Cryptographic execution port backed by an admitted fat `.npkg v3` kernel bundle.
///
/// Aspen's workspace keeps `0` third-party PQ crates in `Cargo.lock`; production deployments bind
/// this port to the `NoStdLeanKernel`-admitted `.npkg v3` binary kernels rather than substituting
/// stand-in hash functions.
pub trait HybridPqCryptoPort {
    fn decapsulate_and_verify(
        &self,
        bundle: &super::intake::AdmittedNpkgV3CryptoBundle,
        exchange: &HybridPqPeerWireExchange,
        computed_transcript_ref: &str,
    ) -> Result<VerifiedHybridPqSecrets, molten_core::fabric_transport::HybridPqIssue>;
}

/// Established hybrid PQ session with redacted traffic keys and canonical handshake receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HybridPqEstablishedSession {
    pub receipt: molten_core::fabric_transport::HybridPqHandshakeReceipt,
    pub tx_key: super::intake::RedactedSessionKey32,
    pub rx_key: super::intake::RedactedSessionKey32,
    pub non_claims: Vec<molten_core::fabric_transport::HybridPqNonClaim>,
}

/// Durable non-rollback persistence port for stateful `LMS/HSS` leaf high-water counters.
///
/// Without a persistent implementation backed by monotonic host/TPM storage, in-memory tracking
/// resets across process restarts (declared in
/// [`HybridPqNonClaim::InMemoryLmsHighWaterResetsOnRestartWithoutPersistentStore`]).
pub trait LmsLeafStateStorePort {
    fn load_high_water(&self, anchor_id: &str) -> Result<Option<u64>, molten_core::fabric_transport::HybridPqIssue>;
    fn persist_high_water(
        &mut self,
        anchor_id: &str,
        leaf_index: u64,
    ) -> Result<(), molten_core::fabric_transport::HybridPqIssue>;
}

pub(super) struct OfferBuildContext<'a> {
    pub exchange: &'a HybridPqPeerWireExchange,
    pub verified_signatures: VerifiedHybridPqSignatures,
    pub transcript_ref: &'a str,
    pub is_initiator: bool,
    pub persisted_prev: Option<u64>,
}

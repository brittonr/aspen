//! Supporting types, cryptographic ports, and Preserves receipt projection for the hybrid
//! post-quantum mesh gate.

mod receipts;
mod types;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PeerHandshakeRole {
    Initiator,
    Responder,
}

pub use receipts::HYBRID_PQ_DENIAL_RECEIPT_SCHEMA;
pub use receipts::build_hybrid_pq_denial;
pub use receipts::project_hybrid_pq_handshake_receipt;
pub use types::AdmittedMeshHybridPqSession;
pub use types::HybridPqDenialReceipt;
pub use types::MeshHybridPqCryptoPort;
pub use types::MeshHybridPqWireExchange;
pub use types::MeshNld1VerifierPort;
pub use types::MeshNpkgV3BundleEnvelope;
pub use types::MeshVerifiedPqSecrets;
pub use types::RedactedMeshKey32;

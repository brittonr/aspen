//! Hybrid post-quantum (`X25519 + ML-KEM-1024 + ML-DSA-87 + LMS/HSS`) `.npkg v3` bundle
//! admission, suite negotiation, stateful `LMS/HSS` non-rollback tracking, and domain-separated
//! BLAKE3 session key derivation shell for `IrohPeerMesh` (`molten/mesh-pool/2`).
//!
//! # Honest Cryptographic Non-Claims
//! `Cargo.lock` carries zero native `ml-kem`, `ml-dsa`, `lms-hss`, or `x25519-dalek` crates.
//! This shell enforces `.npkg v3` `NoStdLeanKernel` (`NLD1`) admission, `.unpkg` refusal,
//! downgrade refusal, transcript binding, monotonic `LMS/HSS` leaf-index non-rollback, and real
//! domain-separated BLAKE3 session key derivation (`aspen-mesh-hybrid-pq-v1`), while delegating
//! actual `X25519` / `ML-KEM-1024` / `ML-DSA-87` / `LMS/HSS` cryptographic execution to an
//! explicitly admitted [`HybridPqCryptoPort`] backed by a verified fat `x86_64`+`aarch64`
//! `.npkg v3` bundle.

#[path = "hybrid_pq/handshake.rs"]
mod handshake;
#[path = "hybrid_pq/intake.rs"]
mod intake;
#[cfg(test)]
#[path = "hybrid_pq/tests.rs"]
mod tests;
#[cfg(test)]
#[path = "hybrid_pq/testsupport.rs"]
mod testsupport;
#[path = "hybrid_pq/types.rs"]
mod types;

pub use handshake::HybridPqSessionNegotiator;
pub use intake::AdmittedNpkgV3CryptoBundle;
pub use intake::NoStdLeanKernelPort;
pub use intake::NpkgV3BundleEnvelope;
pub use intake::RedactedSessionKey32;
pub use intake::VerifiedNpkgV3Bundle;
pub use intake::admit_npkg_v3_crypto_bundle;
pub use types::HybridPqCryptoPort;
pub use types::HybridPqEstablishedSession;
pub use types::HybridPqPeerWireExchange;
pub use types::LmsLeafStateStorePort;
pub use types::VerifiedHybridPqSecrets;
pub use types::VerifiedHybridPqSignatures;

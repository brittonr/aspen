//! Real Ed25519 `noble-admit-core` trust-envelope verifier and signing helpers pinned strictly
//! to [`PinnedTrustRoot`].
//!
//! Security invariants:
//! - [`Ed25519TrustSignatureVerifier`] verifies strictly
//!   (`ed25519_dalek::VerifyingKey::verify_strict`) against `pinned_root.public_key_bytes()`, NEVER
//!   against any public key extracted from an untrusted payload.
//! - [`audit_legacy_source_gate_trust_json_only`] is strictly diagnostic and can never produce an
//!   [`AdmittedSourceGateTrust`] witness.
// r[impl molten.trust.noble_admit_core_and_pinned_trust_root]
// r[impl molten.preserves.kamacite_envelope_canonical_v2]
// pqc-interop-quarantine: noble-admit-core v1 pinned Ed25519 trust-root verification interop
// pending ML-DSA-87 trust-root v2 migration

mod anchors;
mod crypto;

pub type Ed25519SigningKey = ed25519_dalek::SigningKey;
pub use molten_capability_authority_core::noble_admit_core::*;

pub use self::anchors::*;
pub use self::crypto::*;

#[cfg(test)]
mod tests;

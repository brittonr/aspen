//! `#![no_std]` `noble-admit-core` trust-root admission kernel and non-deserializable
//! [`PinnedTrustRoot`] boundary for `source-gate-trust`.
//!
//! Security invariants:
//! - [`PinnedTrustRoot`] intentionally does NOT implement `serde::Deserialize` or any untrusted
//!   Preserves/JSON decoder; it can only be constructed from a compiled TCB anchor
//!   ([`PinnedTrustRoot::from_compiled_anchor`]) or a store-root attestation cryptographically
//!   verified against a compiled anchor ([`PinnedTrustRoot::from_attested_store`]).
//! - Every `source-gate-trust` admission call verifies a canonical
//!   `kamacite-preserves-packed-canonical-v2` `vein_envelope` strictly against an externally
//!   supplied `&PinnedTrustRoot` (or `&PinnedTrustRootSet`), never against a public key extracted
//!   from the untrusted payload.
//! - Legacy JSON inspection ([`inspect_legacy_json_audit_only`]) is strictly diagnostic-only and
//!   can never produce an [`AdmittedSourceGateTrust`] witness.
// r[impl molten.trust.noble_admit_core_and_pinned_trust_root]
// r[impl molten.preserves.kamacite_envelope_canonical_v2]

mod envelope;
mod error;
mod pinned_root;
mod verify;

#[cfg(test)]
mod tests;

pub use self::envelope::SOURCE_GATE_TRUST_ENVELOPE_DOMAIN;
pub use self::envelope::SOURCE_GATE_TRUST_ENVELOPE_SCHEMA;
pub use self::envelope::SOURCE_GATE_TRUST_SIGNING_DOMAIN;
pub use self::envelope::STORE_ATTESTATION_ENVELOPE_DOMAIN;
pub use self::envelope::STORE_ATTESTATION_ENVELOPE_SCHEMA;
pub use self::envelope::STORE_ATTESTATION_SIGNING_DOMAIN;
pub use self::envelope::SourceGateTrustClaims;
pub use self::envelope::StoreAnchorAttestationClaims;
pub use self::envelope::seal_source_gate_trust_envelope;
pub use self::envelope::seal_store_anchor_attestation_envelope;
pub use self::error::NobleAdmitError;
pub use self::pinned_root::MAX_PINNED_TRUST_ROOTS;
pub use self::pinned_root::PINNED_ROOT_FINGERPRINT_DOMAIN;
pub use self::pinned_root::PinnedTrustRoot;
pub use self::pinned_root::PinnedTrustRootSet;
pub use self::pinned_root::TrustAnchorOrigin;
pub use self::verify::AdmissionNonClaims;
pub use self::verify::AdmittedSourceGateTrust;
pub use self::verify::LegacyAuditDiagnostic;
pub use self::verify::SignatureScheme;
pub use self::verify::SymmetricKeyedBlake3Verifier;
pub use self::verify::TrustSignatureVerifier;
pub use self::verify::inspect_legacy_json_audit_only;
pub use self::verify::sign_claims_with_symmetric_blake3;
pub use self::verify::verify_source_gate_trust_envelope;
pub use self::verify::verify_source_gate_trust_envelope_with_set;

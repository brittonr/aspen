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

#[path = "verify.rs"]
mod check;
#[path = "error.rs"]
mod fault;
#[path = "pinned_root.rs"]
mod keyring;
#[path = "envelope.rs"]
mod wire;

#[cfg(test)]
mod tests;

pub use self::check::AdmissionNonClaims;
pub use self::check::AdmittedSourceGateTrust;
pub use self::check::LegacyAuditDiagnostic;
pub use self::check::SignatureScheme;
pub use self::check::TrustSignatureVerifier;
pub use self::check::inspect_legacy_json_audit_only;
pub use self::check::verify_source_gate_trust_envelope;
pub use self::check::verify_source_gate_trust_envelope_with_set;
pub use self::fault::NobleAdmitError;
pub use self::keyring::MAX_PINNED_TRUST_ROOTS;
pub use self::keyring::PINNED_ROOT_FINGERPRINT_DOMAIN;
pub use self::keyring::PinnedTrustRoot;
pub use self::keyring::PinnedTrustRootSet;
pub use self::keyring::TrustAnchorOrigin;
pub use self::wire::SOURCE_GATE_TRUST_ENVELOPE_DOMAIN;
pub use self::wire::SOURCE_GATE_TRUST_ENVELOPE_SCHEMA;
pub use self::wire::SOURCE_GATE_TRUST_SIGNING_DOMAIN;
pub use self::wire::STORE_ATTESTATION_ENVELOPE_DOMAIN;
pub use self::wire::STORE_ATTESTATION_ENVELOPE_SCHEMA;
pub use self::wire::STORE_ATTESTATION_SIGNING_DOMAIN;
pub use self::wire::SourceGateTrustClaims;
pub use self::wire::StoreAnchorAttestationClaims;
pub use self::wire::seal_source_gate_trust_envelope;
pub use self::wire::seal_store_anchor_attestation_envelope;

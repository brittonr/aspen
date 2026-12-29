//! `#![no_std]` `noble-admit-core` trust-envelope verifier strictly pinned to
//! [`PinnedTrustRoot`].
// r[impl molten.trust.noble_admit_core_and_pinned_trust_root]
// r[impl molten.preserves.kamacite_envelope_canonical_v2]

use alloc::string::String;

use molten_preserves_core::kamacite_v2::CanonicalBlake3Hex;
use molten_preserves_core::kamacite_v2::VeinEnvelope;

use super::envelope::SOURCE_GATE_TRUST_ENVELOPE_DOMAIN;
use super::envelope::SOURCE_GATE_TRUST_ENVELOPE_SCHEMA;
use super::envelope::SourceGateTrustClaims;
use super::error::NobleAdmitError;
use super::pinned_root::PinnedTrustRoot;
use super::pinned_root::PinnedTrustRootSet;
use super::pinned_root::TrustAnchorOrigin;
use super::pinned_root::fingerprint_public_key;

/// Cryptographic scheme used by a [`TrustSignatureVerifier`] implementation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignatureScheme {
    /// Strict Ed25519 asymmetric signature verification (`ed25519-dalek` /
    /// `artifact-auth-ed25519`).
    Ed25519Strict,
    /// Hybrid post-quantum signature verification (Ed25519 + ML-DSA-87).
    HybridPqMlDsa87,
    /// Non-asymmetric scheme (e.g. symmetric MAC): ALWAYS denied fail-closed by admission.
    UnsupportedNonAsymmetric,
}

impl SignatureScheme {
    pub const fn is_asymmetric(self) -> bool {
        matches!(self, Self::Ed25519Strict | Self::HybridPqMlDsa87)
    }
}

/// Honest non-claims attached to every [`AdmittedSourceGateTrust`] witness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdmissionNonClaims {
    pub is_asymmetric_signature_verified: bool,
    pub is_legacy_json_fallback_used: bool,
}

/// Asymmetric cryptographic signature verification port for `noble-admit-core`.
///
/// Implementations (e.g., `ed25519-dalek` strict verifier in Wave 2 shells) receive
/// `&PinnedTrustRoot` (never a raw public key slice from an untrusted payload), making
/// self-referential public-key verification unrepresentable at the type level.
///
/// Admission entrypoints reject any verifier whose [`Self::scheme`] is not asymmetric fail-closed
/// (`NobleAdmitError::NonAsymmetricSchemeDenied`).
pub trait TrustSignatureVerifier {
    fn scheme(&self) -> SignatureScheme;

    fn verify_against_pinned_root(
        &self,
        pinned_root: &PinnedTrustRoot,
        signing_message: &[u8],
        signature: &[u8],
    ) -> Result<(), NobleAdmitError>;
}

/// Verified `source-gate-trust` admission witness bound to the externally pinned
/// [`PinnedTrustRoot`] fingerprint and canonical Preserves v2 envelope BLAKE3 digest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdmittedSourceGateTrust {
    pub claims: SourceGateTrustClaims,
    pub root_fingerprint: CanonicalBlake3Hex,
    pub root_origin: TrustAnchorOrigin,
    pub envelope_digest: CanonicalBlake3Hex,
    pub payload_digest: CanonicalBlake3Hex,
    pub signature_scheme: SignatureScheme,
    pub non_claims: AdmissionNonClaims,
}

/// Verifies a canonical `kamacite-preserves-packed-canonical-v2` `source-gate-trust` envelope
/// strictly against an externally supplied `&PinnedTrustRoot` and an asymmetric
/// [`TrustSignatureVerifier`].
///
/// Fails closed on:
/// - non-asymmetric verification scheme (`NonAsymmetricSchemeDenied`)
/// - non-canonical Preserves encoding, trailing bytes, or raw JSON input
/// - schema/domain mismatch or tampered payload digest
/// - self-signed / untrusted signer key (`claimed_signer_pubkey != pinned_root`)
/// - invalid asymmetric cryptographic signature under `pinned_root`
pub fn verify_source_gate_trust_envelope(
    envelope_bytes: &[u8],
    pinned_root: &PinnedTrustRoot,
    verifier: &impl TrustSignatureVerifier,
) -> Result<AdmittedSourceGateTrust, NobleAdmitError> {
    if !verifier.scheme().is_asymmetric() {
        return Err(NobleAdmitError::NonAsymmetricSchemeDenied);
    }
    let envelope = VeinEnvelope::decode_canonical_for_schema(
        envelope_bytes,
        SOURCE_GATE_TRUST_ENVELOPE_SCHEMA,
        SOURCE_GATE_TRUST_ENVELOPE_DOMAIN,
        &VeinEnvelope::default_limits(),
    )?;
    let claims = SourceGateTrustClaims::from_packed(envelope.payload())?;
    verify_decoded_claims(claims, &envelope, pinned_root, verifier)
}

/// Verifies a canonical `kamacite-preserves-packed-canonical-v2` `source-gate-trust` envelope
/// against a bounded [`PinnedTrustRootSet`] and an asymmetric [`TrustSignatureVerifier`],
/// resolving the matching pinned root in constant time and verifying strictly against it.
pub fn verify_source_gate_trust_envelope_with_set(
    envelope_bytes: &[u8],
    pinned_roots: &PinnedTrustRootSet,
    verifier: &impl TrustSignatureVerifier,
) -> Result<AdmittedSourceGateTrust, NobleAdmitError> {
    if !verifier.scheme().is_asymmetric() {
        return Err(NobleAdmitError::NonAsymmetricSchemeDenied);
    }
    let envelope = VeinEnvelope::decode_canonical_for_schema(
        envelope_bytes,
        SOURCE_GATE_TRUST_ENVELOPE_SCHEMA,
        SOURCE_GATE_TRUST_ENVELOPE_DOMAIN,
        &VeinEnvelope::default_limits(),
    )?;
    let claims = SourceGateTrustClaims::from_packed(envelope.payload())?;
    let Some(pinned_root) = pinned_roots.find_matching_root(&claims.claimed_signer_pubkey) else {
        return Err(NobleAdmitError::UntrustedSignerNotInPinnedSet {
            claimed_signer_fingerprint: String::from(fingerprint_public_key(&claims.claimed_signer_pubkey).as_hex()),
        });
    };
    verify_decoded_claims(claims, &envelope, pinned_root, verifier)
}

fn verify_decoded_claims(
    claims: SourceGateTrustClaims,
    envelope: &VeinEnvelope,
    pinned_root: &PinnedTrustRoot,
    verifier: &impl TrustSignatureVerifier,
) -> Result<AdmittedSourceGateTrust, NobleAdmitError> {
    let signature_scheme = verifier.scheme();
    if !signature_scheme.is_asymmetric() {
        return Err(NobleAdmitError::NonAsymmetricSchemeDenied);
    }
    if !pinned_root.matches_public_key(&claims.claimed_signer_pubkey) {
        return Err(NobleAdmitError::UntrustedSignerRootMismatch {
            expected_root_fingerprint: String::from(pinned_root.fingerprint_hex()),
            claimed_signer_fingerprint: String::from(fingerprint_public_key(&claims.claimed_signer_pubkey).as_hex()),
        });
    }
    let signing_message = claims.canonical_signing_bytes();
    verifier.verify_against_pinned_root(pinned_root, &signing_message, &claims.signature)?;

    Ok(AdmittedSourceGateTrust {
        claims,
        root_fingerprint: pinned_root.fingerprint().clone(),
        root_origin: pinned_root.origin().clone(),
        envelope_digest: envelope.envelope_digest().clone(),
        payload_digest: envelope.payload_digest().clone(),
        signature_scheme,
        non_claims: AdmissionNonClaims {
            is_asymmetric_signature_verified: true,
            is_legacy_json_fallback_used: false,
        },
    })
}

/// Strictly non-admitting diagnostic record emitted by `--legacy-audit` inspection.
///
/// This type cannot be converted into [`AdmittedSourceGateTrust`] and never feeds admission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyAuditDiagnostic {
    pub is_admitted: bool,
    pub raw_bytes_blake3: CanonicalBlake3Hex,
    pub byte_len: u64,
    pub is_utf8_json_object: bool,
    pub reason: &'static str,
}

/// Inspects raw bytes in read-only `--legacy-audit` diagnostic mode without ever admitting them.
pub fn inspect_legacy_json_audit_only(raw_bytes: &[u8]) -> LegacyAuditDiagnostic {
    let is_utf8_json_object = core::str::from_utf8(raw_bytes)
        .map(|text| {
            let trimmed = text.trim();
            trimmed.starts_with('{') && trimmed.ends_with('}')
        })
        .unwrap_or(false);
    let byte_len = u64::try_from(raw_bytes.len()).unwrap_or(u64::MAX);
    LegacyAuditDiagnostic {
        is_admitted: false,
        raw_bytes_blake3: CanonicalBlake3Hex::of_bytes(raw_bytes),
        byte_len,
        is_utf8_json_object,
        reason: "legacy JSON source-gate-trust is read-only audit diagnostic and can never feed admission",
    }
}

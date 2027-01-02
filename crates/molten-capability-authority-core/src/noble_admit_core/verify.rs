//! `#![no_std]` `noble-admit-core` trust-envelope verifier strictly pinned to
//! [`PinnedTrustRoot`].
// r[impl molten.trust.noble_admit_core_and_pinned_trust_root]
// r[impl molten.preserves.kamacite_envelope_canonical_v2]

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
        pinned_root: &super::keyring::PinnedTrustRoot,
        signing_message: &[u8],
        signature: &[u8],
    ) -> Result<(), super::fault::NobleAdmitError>;
}

/// Verified `source-gate-trust` admission witness bound to the externally pinned
/// [`PinnedTrustRoot`] fingerprint and canonical Preserves v2 envelope BLAKE3 digest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdmittedSourceGateTrust {
    pub claims: super::wire::SourceGateTrustClaims,
    pub root_fingerprint: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex,
    pub root_origin: super::keyring::TrustAnchorOrigin,
    pub envelope_digest: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex,
    pub payload_digest: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex,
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
    pinned_root: &super::keyring::PinnedTrustRoot,
    verifier: &impl TrustSignatureVerifier,
) -> Result<AdmittedSourceGateTrust, super::fault::NobleAdmitError> {
    if !verifier.scheme().is_asymmetric() {
        return Err(super::fault::NobleAdmitError::NonAsymmetricSchemeDenied);
    }
    let envelope = molten_preserves_core::kamacite_v2::VeinEnvelope::decode_canonical_for_schema(
        envelope_bytes,
        molten_preserves_core::kamacite_v2::EnvelopeScope {
            schema_id: super::wire::SOURCE_GATE_TRUST_ENVELOPE_SCHEMA,
            domain_tag: super::wire::SOURCE_GATE_TRUST_ENVELOPE_DOMAIN,
        },
        &molten_preserves_core::kamacite_v2::VeinEnvelope::default_limits(),
    )?;
    let claims = super::wire::SourceGateTrustClaims::from_packed(envelope.payload())?;
    verify_decoded_claims(claims, &envelope, pinned_root, verifier)
}

/// Verifies a canonical `kamacite-preserves-packed-canonical-v2` `source-gate-trust` envelope
/// against a bounded [`PinnedTrustRootSet`] and an asymmetric [`TrustSignatureVerifier`],
/// resolving the matching pinned root in constant time and verifying strictly against it.
pub fn verify_source_gate_trust_envelope_with_set(
    envelope_bytes: &[u8],
    pinned_roots: &super::keyring::PinnedTrustRootSet,
    verifier: &impl TrustSignatureVerifier,
) -> Result<AdmittedSourceGateTrust, super::fault::NobleAdmitError> {
    if !verifier.scheme().is_asymmetric() {
        return Err(super::fault::NobleAdmitError::NonAsymmetricSchemeDenied);
    }
    let envelope = molten_preserves_core::kamacite_v2::VeinEnvelope::decode_canonical_for_schema(
        envelope_bytes,
        molten_preserves_core::kamacite_v2::EnvelopeScope {
            schema_id: super::wire::SOURCE_GATE_TRUST_ENVELOPE_SCHEMA,
            domain_tag: super::wire::SOURCE_GATE_TRUST_ENVELOPE_DOMAIN,
        },
        &molten_preserves_core::kamacite_v2::VeinEnvelope::default_limits(),
    )?;
    let claims = super::wire::SourceGateTrustClaims::from_packed(envelope.payload())?;
    let Some(pinned_root) = pinned_roots.find_matching_root(&claims.claimed_signer_pubkey) else {
        return Err(super::fault::NobleAdmitError::UntrustedSignerNotInPinnedSet {
            claimed_signer_fingerprint: alloc::string::String::from(
                super::keyring::fingerprint_public_key(&claims.claimed_signer_pubkey).as_hex(),
            ),
        });
    };
    debug_assert!(verifier.scheme().is_asymmetric());
    debug_assert!(pinned_root.matches_public_key(&claims.claimed_signer_pubkey));
    verify_decoded_claims(claims, &envelope, pinned_root, verifier)
}

fn verify_decoded_claims(
    claims: super::wire::SourceGateTrustClaims,
    envelope: &molten_preserves_core::kamacite_v2::VeinEnvelope,
    pinned_root: &super::keyring::PinnedTrustRoot,
    verifier: &impl TrustSignatureVerifier,
) -> Result<AdmittedSourceGateTrust, super::fault::NobleAdmitError> {
    let signature_scheme = verifier.scheme();
    if !signature_scheme.is_asymmetric() {
        return Err(super::fault::NobleAdmitError::NonAsymmetricSchemeDenied);
    }
    if !pinned_root.matches_public_key(&claims.claimed_signer_pubkey) {
        return Err(super::fault::NobleAdmitError::UntrustedSignerRootMismatch {
            expected_root_fingerprint: alloc::string::String::from(pinned_root.fingerprint_hex()),
            claimed_signer_fingerprint: alloc::string::String::from(
                super::keyring::fingerprint_public_key(&claims.claimed_signer_pubkey).as_hex(),
            ),
        });
    }
    let signing_message = claims.canonical_signing_bytes();
    verifier.verify_against_pinned_root(pinned_root, &signing_message, &claims.signature)?;
    debug_assert!(signature_scheme.is_asymmetric());
    debug_assert!(!signing_message.is_empty());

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
    pub raw_bytes_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex,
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
    let byte_len = raw_bytes.len() as u64;
    LegacyAuditDiagnostic {
        is_admitted: false,
        raw_bytes_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(raw_bytes),
        byte_len,
        is_utf8_json_object,
        reason: "legacy JSON source-gate-trust is read-only audit diagnostic and can never feed admission",
    }
}

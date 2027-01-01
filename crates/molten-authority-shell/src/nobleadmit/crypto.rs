// pqc-interop-quarantine: noble-admit-core v1 pinned Ed25519 trust-root verification interop
// pending ML-DSA-87 trust-root v2 migration

use super::*;

/// Production strict Ed25519 asymmetric [`TrustSignatureVerifier`] backed by `ed25519-dalek`
/// (`VerifyingKey::verify_strict`) against an externally supplied `&PinnedTrustRoot`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ed25519TrustSignatureVerifier;

impl TrustSignatureVerifier for Ed25519TrustSignatureVerifier {
    fn scheme(&self) -> SignatureScheme {
        SignatureScheme::Ed25519Strict
    }

    fn verify_against_pinned_root(
        &self,
        pinned_root: &PinnedTrustRoot,
        signing_message: &[u8],
        signature: &[u8],
    ) -> core::result::Result<(), NobleAdmitError> {
        let verifying_key = ed25519_dalek::VerifyingKey::from_bytes(pinned_root.public_key_bytes())
            .map_err(|_| NobleAdmitError::SignatureVerificationFailed("pinned Ed25519 public key bytes are invalid"))?;
        let sig_bytes: [u8; 64] = signature
            .try_into()
            .map_err(|_| NobleAdmitError::SignatureVerificationFailed("Ed25519 signature must be exactly 64 bytes"))?;
        let parsed_signature = ed25519_dalek::Signature::from_bytes(&sig_bytes);
        verifying_key.verify_strict(signing_message, &parsed_signature).map_err(|_| {
            NobleAdmitError::SignatureVerificationFailed("Ed25519 verify_strict failed against PinnedTrustRoot")
        })
    }
}

/// Inputs for signing and sealing a canonical `kamacite-preserves-packed-canonical-v2`
/// `source-gate-trust` `vein_envelope`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceGateTrustSignInput<'a> {
    pub host: &'a str,
    pub molten_bin_path: &'a str,
    pub molten_bin_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex,
    pub fleet_tcb_ca_dir: &'a str,
    pub fleet_tcb_pins_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex,
}

/// Signs and seals a canonical `kamacite-preserves-packed-canonical-v2` `source-gate-trust`
/// envelope with `signing_key`.
pub fn sign_and_seal_source_gate_trust_envelope(
    input: SourceGateTrustSignInput<'_>,
    signing_key: &ed25519_dalek::SigningKey,
) -> core::result::Result<molten_preserves_core::kamacite_v2::VeinEnvelope, NobleAdmitError> {
    let mut claims = SourceGateTrustClaims {
        host: String::from(input.host),
        molten_bin_path: String::from(input.molten_bin_path),
        molten_bin_blake3: input.molten_bin_blake3,
        fleet_tcb_ca_dir: String::from(input.fleet_tcb_ca_dir),
        fleet_tcb_pins_blake3: input.fleet_tcb_pins_blake3,
        claimed_signer_pubkey: signing_key.verifying_key().to_bytes(),
        signature: vec![0_u8; 64],
    };
    claims.validate()?;
    let signing_message = claims.canonical_signing_bytes();
    let signature = ed25519_dalek::Signer::sign(signing_key, &signing_message);
    claims.signature = signature.to_bytes().to_vec();
    seal_source_gate_trust_envelope(&claims)
}

/// Signs and seals a canonical store-anchor delegation attestation under a compiled parent anchor
/// signing key.
pub fn sign_and_seal_store_anchor_attestation_envelope(
    store_anchor_label: &str,
    attested_public_key_bytes: [u8; 32],
    parent_signing_key: &ed25519_dalek::SigningKey,
) -> core::result::Result<molten_preserves_core::kamacite_v2::VeinEnvelope, NobleAdmitError> {
    let mut claims = StoreAnchorAttestationClaims {
        store_anchor_label: String::from(store_anchor_label),
        attested_public_key_bytes,
        parent_signer_pubkey: parent_signing_key.verifying_key().to_bytes(),
        signature: vec![0_u8; 64],
    };
    let signing_message = claims.canonical_signing_bytes();
    let signature = ed25519_dalek::Signer::sign(parent_signing_key, &signing_message);
    claims.signature = signature.to_bytes().to_vec();
    seal_store_anchor_attestation_envelope(&claims)
}

/// Strictly verifies a canonical `kamacite-preserves-packed-canonical-v2` `source-gate-trust`
/// envelope against a single externally pinned [`PinnedTrustRoot`] using Ed25519 `verify_strict`.
pub fn verify_source_gate_trust_ed25519(
    envelope_bytes: &[u8],
    pinned_root: &PinnedTrustRoot,
) -> core::result::Result<AdmittedSourceGateTrust, NobleAdmitError> {
    verify_source_gate_trust_envelope(envelope_bytes, pinned_root, &Ed25519TrustSignatureVerifier)
}

/// Strictly verifies a canonical `kamacite-preserves-packed-canonical-v2` `source-gate-trust`
/// envelope against a bounded [`PinnedTrustRootSet`] using Ed25519 `verify_strict`.
pub fn verify_source_gate_trust_ed25519_with_set(
    envelope_bytes: &[u8],
    pinned_roots: &PinnedTrustRootSet,
) -> core::result::Result<AdmittedSourceGateTrust, NobleAdmitError> {
    verify_source_gate_trust_envelope_with_set(envelope_bytes, pinned_roots, &Ed25519TrustSignatureVerifier)
}

/// Derives an attested-store [`PinnedTrustRoot`] from a canonical store-anchor delegation envelope
/// verified strictly against `compiled_parent` using Ed25519 `verify_strict`.
pub fn verify_attested_store_root_ed25519(
    compiled_parent: &PinnedTrustRoot,
    attestation_envelope_bytes: &[u8],
) -> core::result::Result<PinnedTrustRoot, NobleAdmitError> {
    PinnedTrustRoot::from_attested_store(compiled_parent, attestation_envelope_bytes, &Ed25519TrustSignatureVerifier)
}

/// Strictly read-only, non-admitting `--legacy-audit` diagnostic for legacy JSON
/// `source-gate-trust.json` bytes.
pub fn audit_legacy_source_gate_trust_json_only(raw_bytes: &[u8]) -> LegacyAuditDiagnostic {
    inspect_legacy_json_audit_only(raw_bytes)
}

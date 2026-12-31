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

pub type Ed25519SigningKey = ed25519_dalek::SigningKey;
pub use molten_capability_authority_core::noble_admit_core::AdmissionNonClaims;
pub use molten_capability_authority_core::noble_admit_core::AdmittedSourceGateTrust;
pub use molten_capability_authority_core::noble_admit_core::LegacyAuditDiagnostic;
pub use molten_capability_authority_core::noble_admit_core::MAX_PINNED_TRUST_ROOTS;
pub use molten_capability_authority_core::noble_admit_core::NobleAdmitError;
pub use molten_capability_authority_core::noble_admit_core::PINNED_ROOT_FINGERPRINT_DOMAIN;
pub use molten_capability_authority_core::noble_admit_core::PinnedTrustRoot;
pub use molten_capability_authority_core::noble_admit_core::PinnedTrustRootSet;
pub use molten_capability_authority_core::noble_admit_core::SOURCE_GATE_TRUST_ENVELOPE_DOMAIN;
pub use molten_capability_authority_core::noble_admit_core::SOURCE_GATE_TRUST_ENVELOPE_SCHEMA;
pub use molten_capability_authority_core::noble_admit_core::SOURCE_GATE_TRUST_SIGNING_DOMAIN;
pub use molten_capability_authority_core::noble_admit_core::STORE_ATTESTATION_ENVELOPE_DOMAIN;
pub use molten_capability_authority_core::noble_admit_core::STORE_ATTESTATION_ENVELOPE_SCHEMA;
pub use molten_capability_authority_core::noble_admit_core::STORE_ATTESTATION_SIGNING_DOMAIN;
pub use molten_capability_authority_core::noble_admit_core::SignatureScheme;
pub use molten_capability_authority_core::noble_admit_core::SourceGateTrustClaims;
pub use molten_capability_authority_core::noble_admit_core::StoreAnchorAttestationClaims;
pub use molten_capability_authority_core::noble_admit_core::TrustAnchorOrigin;
pub use molten_capability_authority_core::noble_admit_core::TrustSignatureVerifier;
pub use molten_capability_authority_core::noble_admit_core::inspect_legacy_json_audit_only;
pub use molten_capability_authority_core::noble_admit_core::seal_source_gate_trust_envelope;
pub use molten_capability_authority_core::noble_admit_core::seal_store_anchor_attestation_envelope;
pub use molten_capability_authority_core::noble_admit_core::verify_source_gate_trust_envelope;
pub use molten_capability_authority_core::noble_admit_core::verify_source_gate_trust_envelope_with_set;

/// Canonical filename for `kamacite-preserves-packed-canonical-v2` `source-gate-trust` envelopes.
pub const SOURCE_GATE_TRUST_V2_FILE: &str = "source-gate-trust.v2.preserves";

/// Compile-time TCB Ed25519 trust anchor entry bound strictly to `'static` key bytes.
///
/// Requiring `&'static [u8; 32]` guarantees runtime or deserialized payload buffers cannot be
/// inserted into a compiled trust anchor table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompiledTrustAnchor {
    pub label: &'static str,
    pub ed25519_public_key: &'static [u8; 32],
}

/// Companion generation-keyed `source-gate-trust.<molten_b3_prefix16>.v2.preserves` filename so
/// upgrading `molten` and rolling back to `$PREV_GEN` can coexist cleanly in the same state root.
pub fn generation_keyed_source_gate_trust_v2_filename(
    molten_bin_blake3: &molten_preserves_core::kamacite_v2::CanonicalBlake3Hex,
) -> String {
    format!("source-gate-trust.{}.v2.preserves", &molten_bin_blake3.as_hex()[..16])
}

/// Builds a bounded [`PinnedTrustRootSet`] strictly from compile-time `'static`
/// [`CompiledTrustAnchor`] entries, failing closed when `anchors` is empty or exceeds
/// [`MAX_PINNED_TRUST_ROOTS`].
pub fn build_compiled_pinned_trust_root_set(
    anchors: &[CompiledTrustAnchor],
) -> core::result::Result<PinnedTrustRootSet, NobleAdmitError> {
    if anchors.is_empty() {
        return Err(NobleAdmitError::EmptyPinnedRootSet);
    }
    if anchors.len() > MAX_PINNED_TRUST_ROOTS {
        let limit = u64::try_from(MAX_PINNED_TRUST_ROOTS).unwrap_or(64);
        return Err(NobleAdmitError::PinnedRootSetTooLarge { limit });
    }
    let mut roots = Vec::with_capacity(anchors.len());
    for anchor in anchors {
        roots.push(PinnedTrustRoot::from_compiled_anchor(anchor.label, anchor.ed25519_public_key)?);
    }
    PinnedTrustRootSet::from_pinned_roots(roots)
}

/// Builds a bounded [`PinnedTrustRootSet`] from compile-time [`CompiledTrustAnchor`] parents plus
/// optional canonical store-anchor delegation envelopes cryptographically verified under those
/// compiled parents via Ed25519 `verify_strict`.
pub fn build_pinned_trust_root_set_with_attested_stores(
    compiled_anchors: &[CompiledTrustAnchor],
    attested_store_envelopes: &[&[u8]],
) -> core::result::Result<PinnedTrustRootSet, NobleAdmitError> {
    let compiled_set = build_compiled_pinned_trust_root_set(compiled_anchors)?;
    let total = compiled_set.roots().len().saturating_add(attested_store_envelopes.len());
    if total > MAX_PINNED_TRUST_ROOTS {
        let limit = u64::try_from(MAX_PINNED_TRUST_ROOTS).unwrap_or(64);
        return Err(NobleAdmitError::PinnedRootSetTooLarge { limit });
    }
    let mut roots = Vec::with_capacity(total);
    roots.extend_from_slice(compiled_set.roots());
    for &envelope_bytes in attested_store_envelopes {
        let mut verified_child: Option<PinnedTrustRoot> = None;
        let mut last_error: Option<NobleAdmitError> = None;
        for parent in compiled_set.roots() {
            match verify_attested_store_root_ed25519(parent, envelope_bytes) {
                Ok(child) => {
                    verified_child = Some(child);
                    break;
                }
                Err(error) => {
                    last_error = Some(error);
                }
            }
        }
        let Some(child) = verified_child else {
            return Err(last_error.unwrap_or(NobleAdmitError::EmptyPinnedRootSet));
        };
        roots.push(child);
    }
    PinnedTrustRootSet::from_pinned_roots(roots)
}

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

#[cfg(test)]
mod tests;

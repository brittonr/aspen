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
mod tests {

    use super::*;

    fn test_signing_key(seed_byte: u8) -> ed25519_dalek::SigningKey {
        ed25519_dalek::SigningKey::from_bytes(&[seed_byte; 32])
    }

    fn pinned_operator_root() -> PinnedTrustRoot {
        static OPERATOR_PUBKEY: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
        let pk = OPERATOR_PUBKEY.get_or_init(|| test_signing_key(0x21).verifying_key().to_bytes());
        PinnedTrustRoot::from_compiled_anchor("compiled-operator-ed25519-root", pk).expect("compiled root")
    }

    fn sample_input() -> SourceGateTrustSignInput<'static> {
        SourceGateTrustSignInput {
            host: "aspen1",
            molten_bin_path: "/run/current-system/sw/bin/molten",
            molten_bin_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"molten-binary-v2"),
            fleet_tcb_ca_dir: "/etc/onixos/fleet-tcb-ca-path",
            fleet_tcb_pins_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(
                b"fleet-tcb-pins-v2",
            ),
        }
    }

    // r[verify molten.trust.noble_admit_core_and_pinned_trust_root]
    // r[verify molten.preserves.kamacite_envelope_canonical_v2]
    #[test]
    fn ed25519_verifier_admits_valid_v2_envelope_and_denies_self_signed_and_tampered() {
        let operator_key = test_signing_key(0x21);
        let attacker_key = test_signing_key(0x99);
        let pinned_root = pinned_operator_root();
        let pinned_set = PinnedTrustRootSet::from_pinned_roots(vec![pinned_root.clone()]).expect("pinned set");

        let valid_env =
            sign_and_seal_source_gate_trust_envelope(sample_input(), &operator_key).expect("seal operator envelope");
        let admitted =
            verify_source_gate_trust_ed25519(valid_env.canonical_bytes(), &pinned_root).expect("admit valid");
        assert_eq!(admitted.signature_scheme, SignatureScheme::Ed25519Strict);
        assert!(admitted.non_claims.is_asymmetric_signature_verified);
        assert!(!admitted.non_claims.is_legacy_json_fallback_used);
        assert_eq!(admitted.root_fingerprint, *pinned_root.fingerprint());
        assert_eq!(admitted.envelope_digest, *valid_env.envelope_digest());

        let admitted_via_set =
            verify_source_gate_trust_ed25519_with_set(valid_env.canonical_bytes(), &pinned_set).expect("admit via set");
        assert_eq!(admitted_via_set, admitted);

        // Self-signed attacker envelope carrying attacker's own valid Ed25519 pubkey + signature MUST DENY.
        let self_signed =
            sign_and_seal_source_gate_trust_envelope(sample_input(), &attacker_key).expect("seal attacker envelope");
        assert!(matches!(
            verify_source_gate_trust_ed25519(self_signed.canonical_bytes(), &pinned_root),
            Err(NobleAdmitError::UntrustedSignerRootMismatch { .. })
        ));
        assert!(matches!(
            verify_source_gate_trust_ed25519_with_set(self_signed.canonical_bytes(), &pinned_set),
            Err(NobleAdmitError::UntrustedSignerNotInPinnedSet { .. })
        ));

        // Envelope claiming operator pubkey but signed with attacker key MUST DENY with InvalidSignature.
        let mut forged_sig_claims = SourceGateTrustClaims {
            host: String::from("aspen1"),
            molten_bin_path: String::from("/run/current-system/sw/bin/molten"),
            molten_bin_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"molten-binary-v2"),
            fleet_tcb_ca_dir: String::from("/etc/onixos/fleet-tcb-ca-path"),
            fleet_tcb_pins_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(
                b"fleet-tcb-pins-v2",
            ),
            claimed_signer_pubkey: operator_key.verifying_key().to_bytes(),
            signature: vec![0_u8; 64],
        };
        let forged_sig = ed25519_dalek::Signer::sign(&attacker_key, &forged_sig_claims.canonical_signing_bytes());
        forged_sig_claims.signature = forged_sig.to_bytes().to_vec();
        let forged_env = seal_source_gate_trust_envelope(&forged_sig_claims).expect("seal forged claims");
        assert!(matches!(
            verify_source_gate_trust_ed25519(forged_env.canonical_bytes(), &pinned_root),
            Err(NobleAdmitError::SignatureVerificationFailed(_))
        ));

        // Bit-flipped wire byte MUST DENY fail-closed.
        let mut mutated = valid_env.to_canonical_bytes();
        let last = mutated.len().saturating_sub(2);
        mutated[last] ^= 0xff;
        assert!(verify_source_gate_trust_ed25519(&mutated, &pinned_root).is_err());

        // Legacy JSON MUST DENY admission and only emit non-admitting diagnostic under audit.
        let legacy_json = br#"{"schema":"molten-node-source-trust-v2-mantle","host":"aspen1"}"#;
        assert!(matches!(
            verify_source_gate_trust_ed25519(legacy_json, &pinned_root),
            Err(NobleAdmitError::Envelope(_))
        ));
        let audit = audit_legacy_source_gate_trust_json_only(legacy_json);
        assert!(!audit.is_admitted);
        assert!(audit.is_utf8_json_object);
    }

    // r[verify molten.trust.noble_admit_core_and_pinned_trust_root]
    #[test]
    fn ed25519_attested_store_delegation_admits_child_and_denies_forged_parent() {
        let parent_key = test_signing_key(0x21);
        let child_key = test_signing_key(0x33);
        let attacker_key = test_signing_key(0x77);
        let compiled_parent = pinned_operator_root();

        let delegation = sign_and_seal_store_anchor_attestation_envelope(
            "nix-store-attested-root",
            child_key.verifying_key().to_bytes(),
            &parent_key,
        )
        .expect("seal delegation");
        let store_root =
            verify_attested_store_root_ed25519(&compiled_parent, delegation.canonical_bytes()).expect("admit store");
        assert!(matches!(store_root.origin(), TrustAnchorOrigin::AttestedStore { .. }));

        let env = sign_and_seal_source_gate_trust_envelope(sample_input(), &child_key).expect("seal child env");
        let admitted = verify_source_gate_trust_ed25519(env.canonical_bytes(), &store_root).expect("admit child");
        assert_eq!(admitted.root_fingerprint, *store_root.fingerprint());

        // Forged delegation signed by attacker MUST DENY.
        let forged = sign_and_seal_store_anchor_attestation_envelope(
            "forged-store-root",
            child_key.verifying_key().to_bytes(),
            &attacker_key,
        )
        .expect("seal forged delegation");
        assert!(matches!(
            verify_attested_store_root_ed25519(&compiled_parent, forged.canonical_bytes()),
            Err(NobleAdmitError::UntrustedSignerRootMismatch { .. })
        ));
    }
}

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
        fleet_tcb_pins_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"fleet-tcb-pins-v2"),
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
    let admitted = verify_source_gate_trust_ed25519(valid_env.canonical_bytes(), &pinned_root).expect("admit valid");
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
        fleet_tcb_pins_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"fleet-tcb-pins-v2"),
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

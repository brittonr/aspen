//! Unit tests for `noble-admit-core` and [`PinnedTrustRoot`].
// r[verify molten.trust.noble_admit_core_and_pinned_trust_root]
// r[verify molten.preserves.kamacite_envelope_canonical_v2]

use alloc::string::String;
use alloc::vec;

use molten_preserves_core::kamacite_v2::CanonicalBlake3Hex;
use molten_preserves_core::kamacite_v2::VeinEnvelopeError;

use super::*;

fn sample_claims(root: &PinnedTrustRoot) -> SourceGateTrustClaims {
    let mut claims = SourceGateTrustClaims {
        host: String::from("aspen1"),
        molten_bin_path: String::from("/nix/store/aaa111-molten/bin/molten"),
        molten_bin_blake3: CanonicalBlake3Hex::of_bytes(b"molten-binary-v1"),
        fleet_tcb_ca_dir: String::from("/etc/onixos/fleet-tcb-ca"),
        fleet_tcb_pins_blake3: CanonicalBlake3Hex::of_bytes(b"fleet-tcb-pins-v1"),
        claimed_signer_pubkey: *root.public_key_bytes(),
        signature: vec![0_u8; 32],
    };
    let signing_bytes = claims.canonical_signing_bytes();
    claims.signature = sign_claims_with_symmetric_blake3(root, &signing_bytes);
    claims
}

#[test]
fn valid_canonical_v2_envelope_admits_under_compiled_pinned_trust_root() {
    let root = PinnedTrustRoot::from_compiled_anchor("aspen-fleet-tcb-root-v1", [0x11_u8; 32]).expect("compiled root");
    let claims = sample_claims(&root);
    let envelope = seal_source_gate_trust_envelope(&claims).expect("seal source-gate-trust envelope");

    let admitted = verify_source_gate_trust_envelope(envelope.canonical_bytes(), &root, &SymmetricKeyedBlake3Verifier)
        .expect("valid envelope must admit");

    assert_eq!(admitted.root_fingerprint, *root.fingerprint());
    assert_eq!(admitted.root_origin, TrustAnchorOrigin::CompiledAnchor);
    assert_eq!(admitted.envelope_digest, *envelope.envelope_digest());
    assert_eq!(admitted.payload_digest, *envelope.payload_digest());
    assert_eq!(admitted.claims, claims);
    assert_eq!(admitted.signature_scheme, SignatureScheme::SymmetricKeyedBlake3Mac);
    assert!(!admitted.non_claims.is_asymmetric_signature_verified);
    assert!(!admitted.non_claims.is_legacy_json_fallback_used);
}

#[test]
fn self_signed_attacker_envelope_denies_fail_closed_against_pinned_root_and_set() {
    let operator_root = PinnedTrustRoot::from_compiled_anchor("operator-root", [0x11_u8; 32]).expect("operator root");
    let attacker_root = PinnedTrustRoot::from_compiled_anchor("attacker-root", [0x99_u8; 32]).expect("attacker root");

    // Attacker embeds their own public key in the payload and produces a valid signature under it.
    let attacker_claims = sample_claims(&attacker_root);
    let attacker_envelope = seal_source_gate_trust_envelope(&attacker_claims).expect("seal attacker envelope");

    // Verification against operator's PinnedTrustRoot MUST DENY fail-closed.
    let err = verify_source_gate_trust_envelope(
        attacker_envelope.canonical_bytes(),
        &operator_root,
        &SymmetricKeyedBlake3Verifier,
    )
    .expect_err("self-signed attacker envelope must deny");
    assert!(matches!(err, NobleAdmitError::UntrustedSignerRootMismatch { .. }));

    // Verification against PinnedTrustRootSet containing only operator_root MUST DENY fail-closed.
    let pinned_set = PinnedTrustRootSet::from_pinned_roots(vec![operator_root]).expect("pinned set");
    let set_err = verify_source_gate_trust_envelope_with_set(
        attacker_envelope.canonical_bytes(),
        &pinned_set,
        &SymmetricKeyedBlake3Verifier,
    )
    .expect_err("self-signed attacker envelope must deny against pinned set");
    assert!(matches!(set_err, NobleAdmitError::UntrustedSignerNotInPinnedSet { .. }));
}

#[test]
fn attested_store_root_requires_compiled_parent_signature_and_prevents_trust_on_file() {
    let compiled_parent = PinnedTrustRoot::from_compiled_anchor("compiled-root", [0x22_u8; 32]).expect("parent");
    let wrong_parent = PinnedTrustRoot::from_compiled_anchor("wrong-root", [0x33_u8; 32]).expect("wrong parent");

    let mut delegation = StoreAnchorAttestationClaims {
        store_anchor_label: String::from("attested-store-root-v1"),
        attested_public_key_bytes: [0x44_u8; 32],
        parent_signer_pubkey: *compiled_parent.public_key_bytes(),
        signature: vec![0_u8; 32],
    };
    let sig_msg = delegation.canonical_signing_bytes();
    delegation.signature = sign_claims_with_symmetric_blake3(&compiled_parent, &sig_msg);
    let delegation_env = seal_store_anchor_attestation_envelope(&delegation).expect("seal delegation");

    // Attestation signed by compiled_parent succeeds under compiled_parent.
    let store_root = PinnedTrustRoot::from_attested_store(
        &compiled_parent,
        delegation_env.canonical_bytes(),
        &SymmetricKeyedBlake3Verifier,
    )
    .expect("attested store root");
    assert!(matches!(store_root.origin(), TrustAnchorOrigin::AttestedStore { .. }));

    // Attestation fails closed against a different compiled parent.
    assert!(matches!(
        PinnedTrustRoot::from_attested_store(
            &wrong_parent,
            delegation_env.canonical_bytes(),
            &SymmetricKeyedBlake3Verifier
        ),
        Err(NobleAdmitError::UntrustedSignerRootMismatch { .. })
    ));

    // Chaining a second attested store root off a non-compiled store root denies fail-closed.
    assert_eq!(
        PinnedTrustRoot::from_attested_store(
            &store_root,
            delegation_env.canonical_bytes(),
            &SymmetricKeyedBlake3Verifier
        ),
        Err(NobleAdmitError::ParentAnchorNotCompiled)
    );

    // Valid source-gate-trust envelope signed by the attested store root admits cleanly.
    let claims = sample_claims(&store_root);
    let env = seal_source_gate_trust_envelope(&claims).expect("seal claims");
    let admitted = verify_source_gate_trust_envelope(env.canonical_bytes(), &store_root, &SymmetricKeyedBlake3Verifier)
        .expect("admit under attested store root");
    assert_eq!(admitted.root_fingerprint, *store_root.fingerprint());
}

#[test]
fn forged_signature_tampered_bytes_zero_key_and_legacy_json_all_fail_closed() {
    let root = PinnedTrustRoot::from_compiled_anchor("operator-root", [0x55_u8; 32]).expect("root");

    // All-zero anchor key denies fail-closed.
    assert!(matches!(
        PinnedTrustRoot::from_compiled_anchor("zero", [0_u8; 32]),
        Err(NobleAdmitError::InvalidTrustAnchor(_))
    ));

    // Forged signature with pinned root's pubkey denies fail-closed.
    let mut forged = sample_claims(&root);
    forged.signature[0] ^= 0xff;
    let forged_env = seal_source_gate_trust_envelope(&forged).expect("seal forged");
    assert!(matches!(
        verify_source_gate_trust_envelope(forged_env.canonical_bytes(), &root, &SymmetricKeyedBlake3Verifier),
        Err(NobleAdmitError::SignatureVerificationFailed(_))
    ));

    // Single-byte tampered payload denies fail-closed at envelope digest verification.
    let valid_env = seal_source_gate_trust_envelope(&sample_claims(&root)).expect("seal valid");
    let mut mutated = valid_env.to_canonical_bytes();
    let pos = mutated.windows(6).position(|window| window == b"aspen1").expect("locate host");
    mutated[pos + 5] = b'9';
    assert!(matches!(
        verify_source_gate_trust_envelope(&mutated, &root, &SymmetricKeyedBlake3Verifier),
        Err(NobleAdmitError::Envelope(VeinEnvelopeError::PayloadDigestMismatch { .. }))
    ));

    // Raw legacy JSON never admits; `--legacy-audit` diagnostic explicitly reports non-admitted.
    let legacy_json = br#"{"schema":"molten-node-source-trust-v2-mantle","host":"aspen1"}"#;
    assert!(matches!(
        verify_source_gate_trust_envelope(legacy_json, &root, &SymmetricKeyedBlake3Verifier),
        Err(NobleAdmitError::Envelope(VeinEnvelopeError::Decode(_)))
    ));
    let diag = inspect_legacy_json_audit_only(legacy_json);
    assert!(!diag.is_admitted);
    assert!(diag.is_utf8_json_object);
}

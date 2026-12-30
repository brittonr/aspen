//! Unit tests for `noble-admit-core` and [`PinnedTrustRoot`].
// r[verify molten.trust.noble_admit_core_and_pinned_trust_root]
// r[verify molten.preserves.kamacite_envelope_canonical_v2]

use super::*;

const OPERATOR_SK: [u8; 32] = [0x11_u8; 32];
const ATTACKER_SK: [u8; 32] = [0x99_u8; 32];
const PARENT_SK: [u8; 32] = [0x22_u8; 32];
const WRONG_PARENT_SK: [u8; 32] = [0x33_u8; 32];
const STORE_SK: [u8; 32] = [0x44_u8; 32];

// Compile-time static public key anchors (distinct from private signing keys).
static OPERATOR_PK: [u8; 32] = [
    0x71, 0x1a, 0x2b, 0x3c, 0x4d, 0x5e, 0x6f, 0x70, 0x81, 0x92, 0xa3, 0xb4, 0xc5, 0xd6, 0xe7, 0xf8, 0x19, 0x2a, 0x3b,
    0x4c, 0x5d, 0x6e, 0x7f, 0x80, 0x91, 0xa2, 0xb3, 0xc4, 0xd5, 0xe6, 0xf7, 0x08,
];
static ATTACKER_PK: [u8; 32] = [0xaa_u8; 32];
static PARENT_PK: [u8; 32] = [0xbb_u8; 32];
static WRONG_PARENT_PK: [u8; 32] = [0xcc_u8; 32];
static STORE_PK: [u8; 32] = [0xdd_u8; 32];
static ZERO_PK: [u8; 32] = [0x00_u8; 32];

/// Test-only asymmetric oracle verifier mapping registered public keys to distinct private secrets
/// so public key bytes alone can NEVER forge a valid signature in unit tests.
struct TestAsymmetricOracle {
    secrets_by_pubkey: alloc::collections::BTreeMap<[u8; 32], [u8; 32]>,
}

impl TestAsymmetricOracle {
    fn new() -> Self {
        let mut map = alloc::collections::BTreeMap::new();
        map.insert(OPERATOR_PK, OPERATOR_SK);
        map.insert(ATTACKER_PK, ATTACKER_SK);
        map.insert(PARENT_PK, PARENT_SK);
        map.insert(WRONG_PARENT_PK, WRONG_PARENT_SK);
        map.insert(STORE_PK, STORE_SK);
        Self { secrets_by_pubkey: map }
    }

    fn sign(&self, secret_key: &[u8; 32], message: &[u8]) -> alloc::vec::Vec<u8> {
        let sig_tag =
            molten_preserves_core::kamacite_v2::keyed_domain_mac("test.asymmetric.sig.v1", secret_key, message);
        let pub_bind = molten_preserves_core::kamacite_v2::domain_blake3_bytes("test.asymmetric.bind.v1", secret_key);
        let mut out = alloc::vec::Vec::with_capacity(64);
        out.extend_from_slice(&sig_tag);
        out.extend_from_slice(&pub_bind);
        out
    }
}

impl TrustSignatureVerifier for TestAsymmetricOracle {
    fn scheme(&self) -> SignatureScheme {
        SignatureScheme::Ed25519Strict
    }

    fn verify_against_pinned_root(
        &self,
        pinned_root: &PinnedTrustRoot,
        signing_message: &[u8],
        signature: &[u8],
    ) -> Result<(), NobleAdmitError> {
        let Some(secret_key) = self.secrets_by_pubkey.get(pinned_root.public_key_bytes()) else {
            return Err(NobleAdmitError::SignatureVerificationFailed("unknown pinned key"));
        };
        let expected = self.sign(secret_key, signing_message);
        if signature.len() != expected.len()
            || !molten_preserves_core::kamacite_v2::constant_time_eq(signature, &expected)
        {
            return Err(NobleAdmitError::SignatureVerificationFailed("asymmetric signature mismatch"));
        }
        Ok(())
    }
}

/// Planted-negative verifier using a forgeable symmetric MAC over public key bytes.
struct PlantedForgeableMacVerifier;

impl TrustSignatureVerifier for PlantedForgeableMacVerifier {
    fn scheme(&self) -> SignatureScheme {
        SignatureScheme::UnsupportedNonAsymmetric
    }

    fn verify_against_pinned_root(
        &self,
        pinned_root: &PinnedTrustRoot,
        signing_message: &[u8],
        signature: &[u8],
    ) -> Result<(), NobleAdmitError> {
        let expected = molten_preserves_core::kamacite_v2::keyed_domain_mac(
            SOURCE_GATE_TRUST_SIGNING_DOMAIN,
            pinned_root.public_key_bytes(),
            signing_message,
        );
        if molten_preserves_core::kamacite_v2::constant_time_eq(signature, &expected) {
            Ok(())
        } else {
            Err(NobleAdmitError::SignatureVerificationFailed("mac mismatch"))
        }
    }
}

fn sample_claims(oracle: &TestAsymmetricOracle, pubkey: &[u8; 32], secret: &[u8; 32]) -> SourceGateTrustClaims {
    let mut claims = SourceGateTrustClaims {
        host: alloc::string::String::from("aspen1"),
        molten_bin_path: alloc::string::String::from("/nix/store/aaa111-molten/bin/molten"),
        molten_bin_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"molten-binary-v1"),
        fleet_tcb_ca_dir: alloc::string::String::from("/etc/onixos/fleet-tcb-ca"),
        fleet_tcb_pins_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"fleet-tcb-pins-v1"),
        claimed_signer_pubkey: *pubkey,
        signature: alloc::vec![0_u8; 64],
    };
    let signing_bytes = claims.canonical_signing_bytes();
    claims.signature = oracle.sign(secret, &signing_bytes);
    claims
}

#[test]
fn valid_canonical_v2_envelope_admits_under_compiled_pinned_trust_root() {
    let oracle = TestAsymmetricOracle::new();
    let root = PinnedTrustRoot::from_compiled_anchor("aspen-fleet-tcb-root-v1", &OPERATOR_PK).expect("compiled root");
    let claims = sample_claims(&oracle, &OPERATOR_PK, &OPERATOR_SK);
    let envelope = seal_source_gate_trust_envelope(&claims).expect("seal source-gate-trust envelope");

    let admitted = verify_source_gate_trust_envelope(envelope.canonical_bytes(), &root, &oracle)
        .expect("valid envelope must admit");

    assert_eq!(admitted.root_fingerprint, *root.fingerprint());
    assert_eq!(admitted.root_origin, TrustAnchorOrigin::CompiledAnchor);
    assert_eq!(admitted.envelope_digest, *envelope.envelope_digest());
    assert_eq!(admitted.payload_digest, *envelope.payload_digest());
    assert_eq!(admitted.claims, claims);
    assert_eq!(admitted.signature_scheme, SignatureScheme::Ed25519Strict);
    assert!(admitted.non_claims.is_asymmetric_signature_verified);
    assert!(!admitted.non_claims.is_legacy_json_fallback_used);
}

#[test]
fn self_signed_attacker_envelope_denies_fail_closed_against_pinned_root_and_set() {
    let oracle = TestAsymmetricOracle::new();
    let operator_root = PinnedTrustRoot::from_compiled_anchor("operator-root", &OPERATOR_PK).expect("operator root");

    // Attacker embeds their own public key in the payload and signs validly with attacker secret.
    let attacker_claims = sample_claims(&oracle, &ATTACKER_PK, &ATTACKER_SK);
    let attacker_envelope = seal_source_gate_trust_envelope(&attacker_claims).expect("seal attacker envelope");

    let err = verify_source_gate_trust_envelope(attacker_envelope.canonical_bytes(), &operator_root, &oracle)
        .expect_err("self-signed attacker envelope must deny");
    assert!(matches!(err, NobleAdmitError::UntrustedSignerRootMismatch { .. }));

    let pinned_set = PinnedTrustRootSet::from_pinned_roots(alloc::vec![operator_root]).expect("pinned set");
    let set_err = verify_source_gate_trust_envelope_with_set(attacker_envelope.canonical_bytes(), &pinned_set, &oracle)
        .expect_err("self-signed attacker envelope must deny against pinned set");
    assert!(matches!(set_err, NobleAdmitError::UntrustedSignerNotInPinnedSet { .. }));
}

#[test]
fn planted_negative_public_key_mac_forgery_and_non_asymmetric_verifier_deny_fail_closed() {
    let oracle = TestAsymmetricOracle::new();
    let root = PinnedTrustRoot::from_compiled_anchor("operator-root", &OPERATOR_PK).expect("root");

    // Attacker knows only public key bytes (`OPERATOR_PK`) and forges a keyed-BLAKE3 MAC using
    // those public bytes over the signing message.
    let mut forged = SourceGateTrustClaims {
        host: alloc::string::String::from("aspen1"),
        molten_bin_path: alloc::string::String::from("/nix/store/aaa111-molten/bin/molten"),
        molten_bin_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"attacker-binary"),
        fleet_tcb_ca_dir: alloc::string::String::from("/etc/onixos/fleet-tcb-ca"),
        fleet_tcb_pins_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"attacker-pins"),
        claimed_signer_pubkey: *root.public_key_bytes(),
        signature: alloc::vec![0_u8; 32],
    };
    let signing_bytes = forged.canonical_signing_bytes();
    forged.signature = molten_preserves_core::kamacite_v2::keyed_domain_mac(
        SOURCE_GATE_TRUST_SIGNING_DOMAIN,
        root.public_key_bytes(),
        &signing_bytes,
    )
    .to_vec();
    let forged_env = seal_source_gate_trust_envelope(&forged).expect("seal forged MAC envelope");

    // 1. Even if a caller plugs in a non-asymmetric MAC verifier, admission MUST deny fail-closed!
    assert_eq!(
        verify_source_gate_trust_envelope(forged_env.canonical_bytes(), &root, &PlantedForgeableMacVerifier),
        Err(NobleAdmitError::NonAsymmetricSchemeDenied)
    );
    let pinned_set = PinnedTrustRootSet::from_pinned_roots(alloc::vec![root.clone()]).expect("pinned set");
    assert_eq!(
        verify_source_gate_trust_envelope_with_set(
            forged_env.canonical_bytes(),
            &pinned_set,
            &PlantedForgeableMacVerifier
        ),
        Err(NobleAdmitError::NonAsymmetricSchemeDenied)
    );

    // 2. Under the asymmetric verifier, the public-input MAC forgery ALSO denies fail-closed!
    assert!(matches!(
        verify_source_gate_trust_envelope(forged_env.canonical_bytes(), &root, &oracle),
        Err(NobleAdmitError::SignatureVerificationFailed(_))
    ));

    // 3. `from_attested_store` ALSO denies non-asymmetric verifiers fail-closed!
    let mut forged_delegation = StoreAnchorAttestationClaims {
        store_anchor_label: alloc::string::String::from("forged-store-root"),
        attested_public_key_bytes: ATTACKER_PK,
        parent_signer_pubkey: *root.public_key_bytes(),
        signature: alloc::vec![0_u8; 32],
    };
    let del_msg = forged_delegation.canonical_signing_bytes();
    forged_delegation.signature = molten_preserves_core::kamacite_v2::keyed_domain_mac(
        SOURCE_GATE_TRUST_SIGNING_DOMAIN,
        root.public_key_bytes(),
        &del_msg,
    )
    .to_vec();
    let forged_del_env = seal_store_anchor_attestation_envelope(&forged_delegation).expect("seal forged delegation");
    assert_eq!(
        PinnedTrustRoot::from_attested_store(&root, forged_del_env.canonical_bytes(), &PlantedForgeableMacVerifier),
        Err(NobleAdmitError::NonAsymmetricSchemeDenied)
    );
}

#[test]
fn attested_store_root_requires_compiled_parent_signature_and_prevents_trust_on_file() {
    let oracle = TestAsymmetricOracle::new();
    let compiled_parent = PinnedTrustRoot::from_compiled_anchor("compiled-root", &PARENT_PK).expect("parent");
    let wrong_parent = PinnedTrustRoot::from_compiled_anchor("wrong-root", &WRONG_PARENT_PK).expect("wrong parent");

    let mut delegation = StoreAnchorAttestationClaims {
        store_anchor_label: alloc::string::String::from("attested-store-root-v1"),
        attested_public_key_bytes: STORE_PK,
        parent_signer_pubkey: *compiled_parent.public_key_bytes(),
        signature: alloc::vec![0_u8; 64],
    };
    let sig_msg = delegation.canonical_signing_bytes();
    delegation.signature = oracle.sign(&PARENT_SK, &sig_msg);
    let delegation_env = seal_store_anchor_attestation_envelope(&delegation).expect("seal delegation");

    let store_root = PinnedTrustRoot::from_attested_store(&compiled_parent, delegation_env.canonical_bytes(), &oracle)
        .expect("attested store root");
    assert!(matches!(store_root.origin(), TrustAnchorOrigin::AttestedStore { .. }));

    assert!(matches!(
        PinnedTrustRoot::from_attested_store(&wrong_parent, delegation_env.canonical_bytes(), &oracle),
        Err(NobleAdmitError::UntrustedSignerRootMismatch { .. })
    ));

    assert_eq!(
        PinnedTrustRoot::from_attested_store(&store_root, delegation_env.canonical_bytes(), &oracle),
        Err(NobleAdmitError::ParentAnchorNotCompiled)
    );

    let claims = sample_claims(&oracle, &STORE_PK, &STORE_SK);
    let env = seal_source_gate_trust_envelope(&claims).expect("seal claims");
    let admitted = verify_source_gate_trust_envelope(env.canonical_bytes(), &store_root, &oracle)
        .expect("admit under attested store root");
    assert_eq!(admitted.root_fingerprint, *store_root.fingerprint());
}

#[test]
fn forged_signature_tampered_bytes_zero_key_and_legacy_json_all_fail_closed() {
    let oracle = TestAsymmetricOracle::new();
    let root = PinnedTrustRoot::from_compiled_anchor("operator-root", &OPERATOR_PK).expect("root");

    assert!(matches!(
        PinnedTrustRoot::from_compiled_anchor("zero", &ZERO_PK),
        Err(NobleAdmitError::InvalidTrustAnchor(_))
    ));

    let mut forged = sample_claims(&oracle, &OPERATOR_PK, &OPERATOR_SK);
    forged.signature[0] ^= 0xff;
    let forged_env = seal_source_gate_trust_envelope(&forged).expect("seal forged");
    assert!(matches!(
        verify_source_gate_trust_envelope(forged_env.canonical_bytes(), &root, &oracle),
        Err(NobleAdmitError::SignatureVerificationFailed(_))
    ));

    let valid_env =
        seal_source_gate_trust_envelope(&sample_claims(&oracle, &OPERATOR_PK, &OPERATOR_SK)).expect("seal valid");
    let mut mutated = valid_env.to_canonical_bytes();
    let pos = mutated.windows(6).position(|window| window == b"aspen1").expect("locate host");
    mutated[pos + 5] = b'9';
    assert!(matches!(
        verify_source_gate_trust_envelope(&mutated, &root, &oracle),
        Err(NobleAdmitError::Envelope(
            molten_preserves_core::kamacite_v2::VeinEnvelopeError::PayloadDigestMismatch { .. }
        ))
    ));

    let legacy_json = br#"{"schema":"molten-node-source-trust-v2-mantle","host":"aspen1"}"#;
    assert!(matches!(
        verify_source_gate_trust_envelope(legacy_json, &root, &oracle),
        Err(NobleAdmitError::Envelope(molten_preserves_core::kamacite_v2::VeinEnvelopeError::Decode(_)))
    ));
    let diag = inspect_legacy_json_audit_only(legacy_json);
    assert!(!diag.is_admitted);
    assert!(diag.is_utf8_json_object);
}

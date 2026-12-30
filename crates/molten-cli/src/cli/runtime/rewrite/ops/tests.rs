use super::*;

fn rewrite_test_signing_key(seed_byte: u8) -> ed25519_dalek::SigningKey {
    ed25519_dalek::SigningKey::from_bytes(&[seed_byte; 32])
}

fn rewrite_pinned_test_root_set() -> molten::delegation::noble_admit::PinnedTrustRootSet {
    static REWRITE_PINNED_PK: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    let pk = REWRITE_PINNED_PK.get_or_init(|| rewrite_test_signing_key(0x55).verifying_key().to_bytes());
    let pinned_root = molten::delegation::noble_admit::PinnedTrustRoot::from_compiled_anchor("rewrite-test-root", pk)
        .expect("compiled anchor");
    molten::delegation::noble_admit::PinnedTrustRootSet::from_pinned_roots(vec![pinned_root]).expect("set")
}

fn seal_v2_envelope_to(dir: &std::path::Path, key: &ed25519_dalek::SigningKey) {
    std::fs::create_dir_all(dir).expect("mkdir");
    let env = molten::delegation::noble_admit::sign_and_seal_source_gate_trust_envelope(
        molten::delegation::noble_admit::SourceGateTrustSignInput {
            host: "aspen1",
            molten_bin_path: "/run/current-system/sw/bin/molten",
            molten_bin_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"bin"),
            fleet_tcb_ca_dir: "/etc/onixos/fleet-tcb-ca-path",
            fleet_tcb_pins_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"pins"),
        },
        key,
    )
    .expect("seal v2");
    std::fs::write(dir.join(molten::delegation::noble_admit::SOURCE_GATE_TRUST_V2_FILE), env.canonical_bytes())
        .expect("write v2");
}

#[test]
fn rewrite_source_gate_trust_v2_admits_pinned_root_and_denies_self_signed_and_legacy_audit() {
    let operator_key = rewrite_test_signing_key(0x55);
    let attacker_key = rewrite_test_signing_key(0xaa);
    let pinned_set = rewrite_pinned_test_root_set();

    let workspace = crate::test_support::process_workspace("rewrite-source-gate-v2").expect("workspace");
    let valid_dir = workspace.join("valid");
    seal_v2_envelope_to(&valid_dir, &operator_key);
    let root = molten::node_state::DirectoryRoot::open_existing(&valid_dir).expect("open root");
    let admitted = admit_source_gate_trust_v2_from_root(&root, &pinned_set).expect("admit valid v2");
    assert_eq!(admitted.claims.host, "aspen1");
    assert!(admitted.non_claims.is_asymmetric_signature_verified);
    assert!(!admitted.non_claims.is_legacy_json_fallback_used);

    let attacker_dir = workspace.join("attacker");
    seal_v2_envelope_to(&attacker_dir, &attacker_key);
    let attacker_root = molten::node_state::DirectoryRoot::open_existing(&attacker_dir).expect("open attacker");
    assert!(admit_source_gate_trust_v2_from_root(&attacker_root, &pinned_set).is_err());

    let legacy_dir = workspace.join("legacy");
    std::fs::create_dir_all(&legacy_dir).expect("mkdir legacy");
    std::fs::write(
        legacy_dir.join(molten::delegation::noble_admit::SOURCE_GATE_TRUST_V2_FILE),
        br#"{"schema":"molten-node-source-trust-v1"}"#,
    )
    .expect("write legacy");
    let legacy_root = molten::node_state::DirectoryRoot::open_existing(&legacy_dir).expect("open legacy");
    assert!(admit_source_gate_trust_v2_from_root(&legacy_root, &pinned_set).is_err());
}

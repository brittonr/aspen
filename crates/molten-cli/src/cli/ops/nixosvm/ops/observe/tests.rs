use super::*;

fn observe_test_signing_key(seed_byte: u8) -> ed25519_dalek::SigningKey {
    ed25519_dalek::SigningKey::from_bytes(&[seed_byte; 32])
}

fn observe_pinned_test_root_set() -> molten::delegation::noble_admit::PinnedTrustRootSet {
    static OBSERVE_PINNED_PK: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    let pk = OBSERVE_PINNED_PK.get_or_init(|| observe_test_signing_key(0x61).verifying_key().to_bytes());
    let pinned_root = molten::delegation::noble_admit::PinnedTrustRoot::from_compiled_anchor("observe-test-root", pk)
        .expect("compiled anchor");
    molten::delegation::noble_admit::PinnedTrustRootSet::from_pinned_roots(vec![pinned_root]).expect("set")
}

fn write_signed_v2_trust(
    state_root: &std::path::Path,
    bin_digest: &molten_preserves_core::kamacite_v2::CanonicalBlake3Hex,
    key: &ed25519_dalek::SigningKey,
) {
    let env = molten::delegation::noble_admit::sign_and_seal_source_gate_trust_envelope(
        molten::delegation::noble_admit::SourceGateTrustSignInput {
            host: "vm-node-1",
            molten_bin_path: "/run/current-system/sw/bin/molten",
            molten_bin_blake3: bin_digest.clone(),
            fleet_tcb_ca_dir: "/etc/onixos/fleet-tcb-ca-path",
            fleet_tcb_pins_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"pins"),
        },
        key,
    )
    .expect("seal v2");
    std::fs::write(state_root.join(molten::delegation::noble_admit::SOURCE_GATE_TRUST_V2_FILE), env.canonical_bytes())
        .expect("write v2");
}

struct LegacyAuditPaths {
    obs_out: std::path::PathBuf,
    package_dir: std::path::PathBuf,
}

fn assert_legacy_audit_denies_without_output(state_root: &std::path::Path, paths: LegacyAuditPaths) {
    let LegacyAuditPaths { obs_out, package_dir } = paths;
    std::fs::write(state_root.join(molten::daemon_core::SOURCE_GATE_TRUST_FILE), br#"{"output":"/nix/store/fake"}"#)
        .expect("write legacy json");
    let err = run_state_observe(super::super::super::def::StateObserveInput {
        phase: String::from("pre"),
        target_node: String::from("vm-node-1"),
        state_root: state_root.to_path_buf(),
        package_path: package_dir,
        target: String::from("health-receipt.preserves"),
        out: obs_out.clone(),
        legacy_audit: true,
    })
    .expect_err("--legacy-audit must never admit");
    assert!(err.to_string().contains("read-only"));
    assert!(!obs_out.exists(), "denied legacy-audit must not write an observation receipt");
}

#[test]
fn observed_source_gate_trust_v2_admits_pinned_root_and_denies_self_signed_and_legacy_audit() {
    let operator_key = observe_test_signing_key(0x61);
    let attacker_key = observe_test_signing_key(0xbb);
    let pinned_set = observe_pinned_test_root_set();

    let workspace = crate::test_support::process_workspace("nixosvm-observe-v2").expect("workspace");
    let state_root = workspace.join("state");
    let package_dir = workspace.join("pkg");
    std::fs::create_dir_all(&state_root).expect("mkdir state");
    std::fs::create_dir_all(&package_dir).expect("mkdir pkg");

    let bin_digest = molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"observed-molten-bin");
    write_signed_v2_trust(&state_root, &bin_digest, &operator_key);

    let dir = cap_std::fs::Dir::open_ambient_dir(&state_root, cap_std::ambient_authority()).expect("open dir");
    let admitted = verify_observed_source_gate_trust_v2(
        &dir,
        ExpectedTrustTarget {
            target_node: "vm-node-1",
            expected_bin_blake3: bin_digest.as_hex(),
        },
        &pinned_set,
    )
    .expect("admit valid observed v2");
    assert_eq!(admitted.claims.host, "vm-node-1");
    assert!(admitted.non_claims.is_asymmetric_signature_verified);
    assert!(!admitted.non_claims.is_legacy_json_fallback_used);

    assert!(
        verify_observed_source_gate_trust_v2(
            &dir,
            ExpectedTrustTarget {
                target_node: "vm-node-2",
                expected_bin_blake3: bin_digest.as_hex(),
            },
            &pinned_set,
        )
        .is_err()
    );
    let wrong_bin = molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"other-bin");
    assert!(
        verify_observed_source_gate_trust_v2(
            &dir,
            ExpectedTrustTarget {
                target_node: "vm-node-1",
                expected_bin_blake3: wrong_bin.as_hex(),
            },
            &pinned_set,
        )
        .is_err()
    );

    write_signed_v2_trust(&state_root, &bin_digest, &attacker_key);
    assert!(
        verify_observed_source_gate_trust_v2(
            &dir,
            ExpectedTrustTarget {
                target_node: "vm-node-1",
                expected_bin_blake3: bin_digest.as_hex(),
            },
            &pinned_set,
        )
        .is_err()
    );

    assert_legacy_audit_denies_without_output(&state_root, LegacyAuditPaths {
        obs_out: workspace.join("observation.preserves"),
        package_dir,
    });
}

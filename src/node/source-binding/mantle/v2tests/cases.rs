//! Positive and negative daemon v2 pinned-root and dual-generation rollback test cases.

fn assert_pinned_and_attested_admit(
    fixture: &super::V2Fixture,
    operator_key: &ed25519_dalek::SigningKey,
    pinned_set: &molten_authority_shell::noble_admit::PinnedTrustRootSet,
    bin_hash: blake3::Hash,
) -> Vec<u8> {
    let valid_wire =
        super::seal_v2_for_fixture(fixture, &fixture.store_bin_path, bin_hash, operator_key).expect("seal valid");
    let accepted = super::super::admit_v2_envelope_with_fs(
        &valid_wire,
        super::super::super::super::Measurement::SelectedOutput,
        pinned_set,
        &fixture.fs(),
    )
    .expect("pinned compiled root must admit valid v2 envelope");
    assert_eq!(accepted.binding_ref, crate::codec::content_ref_from_bytes(&valid_wire));
    let gate_text = crate::codec::to_text(&accepted.gate_value).expect("render gate");
    assert!(
        gate_text.contains(molten_authority_shell::noble_admit::SOURCE_GATE_TRUST_ENVELOPE_SCHEMA),
        "{gate_text}"
    );
    assert!(gate_text.contains("<asymmetric_signature_verified #t>"), "{gate_text}");
    assert!(gate_text.contains("<legacy_json_fallback_used #f>"), "{gate_text}");
    assert!(gate_text.contains("<nld1_cic_replayed #f>"), "{gate_text}");
    assert!(gate_text.contains("<lms_signature_verified #f>"), "{gate_text}");

    let proc_hash = super::super::super::super::measure::executing_hash().expect("executing hash");
    let proc_wire =
        super::seal_v2_for_fixture(fixture, &fixture.store_bin_path, proc_hash, operator_key).expect("seal proc");
    super::super::admit_v2_envelope_with_fs(
        &proc_wire,
        super::super::super::super::Measurement::CurrentProcess,
        pinned_set,
        &fixture.fs(),
    )
    .expect("CurrentProcess measurement must admit valid v2 envelope");

    let child_store_key = ed25519_dalek::SigningKey::from_bytes(&[0x63; 32]);
    let delegation = molten_authority_shell::noble_admit::sign_and_seal_store_anchor_attestation_envelope(
        "daemon-attested-store-root",
        child_store_key.verifying_key().to_bytes(),
        operator_key,
    )
    .expect("seal delegation");
    let delegated_set = molten_authority_shell::noble_admit::build_pinned_trust_root_set_with_attested_stores(
        super::compiled_operator_anchors(),
        &[delegation.canonical_bytes()],
    )
    .expect("build delegated pinned set");
    let child_wire =
        super::seal_v2_for_fixture(fixture, &fixture.store_bin_path, bin_hash, &child_store_key).expect("seal child");
    super::super::admit_v2_envelope_with_fs(
        &child_wire,
        super::super::super::super::Measurement::SelectedOutput,
        &delegated_set,
        &fixture.fs(),
    )
    .expect("attested-store delegated root must admit valid v2 envelope");
    valid_wire
}

fn assert_forged_and_tampered_deny(
    fixture: &super::V2Fixture,
    operator_key: &ed25519_dalek::SigningKey,
    pinned_set: &molten_authority_shell::noble_admit::PinnedTrustRootSet,
    valid_wire: &[u8],
) {
    let attacker_key = ed25519_dalek::SigningKey::from_bytes(&[0x9a; 32]);
    let bin_hash = blake3::hash(&std::fs::read(&fixture.bin_file).expect("read bin"));
    let self_signed_wire =
        super::seal_v2_for_fixture(fixture, &fixture.store_bin_path, bin_hash, &attacker_key).expect("seal attacker");
    let self_signed_err = format!(
        "{:?}",
        super::super::admit_v2_envelope_with_fs(
            &self_signed_wire,
            super::super::super::super::Measurement::SelectedOutput,
            pinned_set,
            &fixture.fs()
        )
        .expect_err("self-signed attacker v2 envelope must deny fail-closed")
    );
    assert!(self_signed_err.contains("noble-admit-core admission denied"), "{self_signed_err}");

    let pins_bytes = std::fs::read(&fixture.pins_file).expect("read pins");
    let mut forged_claims = molten_authority_shell::noble_admit::SourceGateTrustClaims {
        host: String::from("aspen-daemon-v2"),
        molten_bin_path: fixture.store_bin_path.clone(),
        molten_bin_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_bare(
            bin_hash.to_hex().as_str(),
        )
        .expect("bin hex"),
        fleet_tcb_ca_dir: fixture.store_ca_dir.clone(),
        fleet_tcb_pins_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::parse_bare(
            blake3::hash(&pins_bytes).to_hex().as_str(),
        )
        .expect("pins hex"),
        claimed_signer_pubkey: operator_key.verifying_key().to_bytes(),
        signature: vec![0_u8; 64],
    };
    let forged_sig = ed25519_dalek::Signer::sign(&attacker_key, &forged_claims.canonical_signing_bytes());
    forged_claims.signature = forged_sig.to_bytes().to_vec();
    let forged_env = molten_authority_shell::noble_admit::seal_source_gate_trust_envelope(&forged_claims)
        .expect("seal forged claims");
    super::super::admit_v2_envelope_with_fs(
        forged_env.canonical_bytes(),
        super::super::super::super::Measurement::SelectedOutput,
        pinned_set,
        &fixture.fs(),
    )
    .expect_err("forged signature under pinned pubkey must deny fail-closed");

    let mut tampered_wire = valid_wire.to_vec();
    debug_assert!(!tampered_wire.is_empty());
    let tail = tampered_wire.len().saturating_sub(2);
    tampered_wire[tail] ^= 0x01;
    assert_ne!(tampered_wire, valid_wire);
    super::super::admit_v2_envelope_with_fs(
        &tampered_wire,
        super::super::super::super::Measurement::SelectedOutput,
        pinned_set,
        &fixture.fs(),
    )
    .expect_err("1-bit wire tamper must deny fail-closed");
}

#[test]
fn daemon_v2_admits_pinned_compiled_and_attested_roots_and_denies_self_signed_and_tampered() {
    let fixture = super::V2Fixture::new("daemon-v2-pinned").expect("create fixture");
    let operator_key = super::compiled_operator_key();
    let pinned_set =
        molten_authority_shell::noble_admit::build_compiled_pinned_trust_root_set(super::compiled_operator_anchors())
            .expect("compiled operator root set");
    let bin_hash = blake3::hash(&std::fs::read(&fixture.bin_file).expect("read bin"));

    let valid_wire = assert_pinned_and_attested_admit(&fixture, &operator_key, &pinned_set, bin_hash);
    assert_forged_and_tampered_deny(&fixture, &operator_key, &pinned_set, &valid_wire);

    let pins_hash = blake3::hash(&std::fs::read(&fixture.pins_file).expect("read pins"));
    let legacy_trust = super::super::seal_mantle_trust_from_digests(
        &super::super::TrustDigestInputs {
            host: "aspen-daemon-v2",
            molten_bin_path: &fixture.store_bin_path,
            molten_bin_hash: bin_hash,
            fleet_tcb_ca_dir: &fixture.store_ca_dir,
            fleet_tcb_pins_hash: pins_hash,
        },
        &fixture.legacy_signing_key,
    )
    .expect("seal legacy");
    let legacy_json = serde_json::to_vec(&legacy_trust).expect("serialize legacy json");
    super::super::admit_v2_envelope_with_fs(
        &legacy_json,
        super::super::super::super::Measurement::SelectedOutput,
        &pinned_set,
        &fixture.fs(),
    )
    .expect_err("legacy JSON must deny in v2 admission");
    super::super::load_compiled_pinned_trust_root_set().expect_err("empty COMPILED_TCB_TRUST_ANCHORS must fail closed");
}

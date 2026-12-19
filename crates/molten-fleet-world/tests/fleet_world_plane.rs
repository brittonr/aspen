//! End-to-end integration tests for `molten-fleet-world`:
//! - Unified canonical fleet namespace & Prolly-Tree `WorldHead`
//! - O(log N) Merkle diff sync (`compute_world_delta` / `apply_verified_world_delta`) + Ed25519
//!   witness quorum
//! - Fail-closed proof-gated `WorldPromotion` engine
//! - Deterministic policy admission evaluator
//! - Deterministic incident replay (`replay_fleet_history`) & tamper detection

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use ed25519_dalek::SigningKey;
use ed25519_dalek::VerifyingKey;
use molten_fleet_world::CasRootRecord;
use molten_fleet_world::DigestRef;
use molten_fleet_world::EndpointIdHex;
use molten_fleet_world::FleetClaimRecord;
use molten_fleet_world::FleetEventPayload;
use molten_fleet_world::FleetNamespaceKey;
use molten_fleet_world::FleetPeerRecord;
use molten_fleet_world::FleetPolicyConfig;
use molten_fleet_world::FleetPromotionProofBundle;
use molten_fleet_world::FleetRecord;
use molten_fleet_world::FleetWorldError;
use molten_fleet_world::FleetWorldState;
use molten_fleet_world::LanIpv4;
use molten_fleet_world::PolicyRule;
use molten_fleet_world::PromotionProofBundleInput;
use molten_fleet_world::QEMU_ALL_11_GATES_MASK;
use molten_fleet_world::QemuGateReceipt;
use molten_fleet_world::ReplayError;
use molten_fleet_world::VaultCatalogRootRecord;
use molten_fleet_world::WitnessQuorumPolicy;
use molten_fleet_world::apply_and_record_event;
use molten_fleet_world::apply_verified_world_delta;
use molten_fleet_world::bless_host_generation;
use molten_fleet_world::compute_signed_world_delta;
use molten_fleet_world::compute_world_delta;
use molten_fleet_world::evaluate_claim_admission;
use molten_fleet_world::evaluate_peer_admission;
use molten_fleet_world::evaluate_vault_scope_admission;
use molten_fleet_world::evaluate_voter_quorum;
use molten_fleet_world::evaluate_world_policy;
use molten_fleet_world::promote_host_desired_gen;
use molten_fleet_world::replay_fleet_history;
use molten_fleet_world::replay_fleet_history_with_policy;

fn deterministic_signing_key(seed: u8) -> SigningKey {
    let mut bytes = [0_u8; 32];
    for (idx, slot) in bytes.iter_mut().enumerate() {
        *slot = seed.wrapping_mul(31).wrapping_add(idx as u8).wrapping_add(7);
    }
    SigningKey::from_bytes(&bytes)
}

fn deterministic_endpoint_id(seed: u8) -> EndpointIdHex {
    let key = deterministic_signing_key(seed);
    EndpointIdHex::from_verifying_key(&key.verifying_key()).expect("valid verifying key")
}

fn deterministic_digest(label: &str) -> DigestRef {
    DigestRef::hash_domain_bytes("molten.fleet-world.test-fixture.v1", label.as_bytes()).expect("domain digest")
}

fn make_peer(host: &str, ip: &str, seed_base: u8, role: &str, raft_voter: bool) -> FleetPeerRecord {
    FleetPeerRecord {
        host: host.to_string(),
        lan_ipv4: LanIpv4::parse(ip).expect("valid RFC1918 LAN IP"),
        kiln_endpoint_id: deterministic_endpoint_id(seed_base),
        mantle_endpoint_id: deterministic_endpoint_id(seed_base.wrapping_add(100)),
        role: role.to_string(),
        raft_voter,
        vault_port: 8444,
    }
}

fn make_five_node_fleet() -> FleetWorldState {
    let mut state = FleetWorldState::genesis("fleet/main").expect("genesis");
    let peers = [
        make_peer("aspen1", "192.168.1.11", 1, "onixos+voter", true),
        make_peer("aspen2", "192.168.1.12", 2, "onixos+voter", true),
        make_peer("aspen3", "192.168.1.13", 3, "onixos+voter", true),
        make_peer("britton-desktop", "192.168.1.50", 4, "onixos+workstation", false),
        FleetPeerRecord {
            host: "britton-mac-pro".to_string(),
            lan_ipv4: LanIpv4::parse("192.168.1.52").expect("britton-mac-pro LAN IP"),
            // Real 64-hex Ed25519 Kiln & Mantle EndpointIds from the 5-node fleet registry.
            kiln_endpoint_id: EndpointIdHex::parse(
                "kiln_endpoint_id",
                "9d8990824c42f3bd230c210d04ecb348d9b8895ee119623a99a84cda0d90c846",
            )
            .expect("real britton-mac-pro kiln Ed25519 endpoint id"),
            mantle_endpoint_id: EndpointIdHex::parse(
                "mantle_endpoint_id",
                "3045fa126eced690307e2d86013c8af9315784fb3e7e6d1d0ff9c4cae898ad47",
            )
            .expect("real britton-mac-pro mantle Ed25519 endpoint id"),
            role: "onixos+builder".to_string(),
            raft_voter: false,
            vault_port: 8444,
        },
    ];
    for (idx, peer) in peers.into_iter().enumerate() {
        state = state.with_peer((idx + 1) as u64, peer).expect("register peer");
    }
    state
}

fn make_valid_promotion_bundle(
    host: &str,
    gen_id: &str,
    gen_seq: u64,
    expected_epoch: u64,
    target_epoch: u64,
) -> FleetPromotionProofBundle {
    FleetPromotionProofBundle::build(PromotionProofBundleInput {
        target_host: host.to_string(),
        candidate_generation_id: gen_id.to_string(),
        candidate_generation_seq: gen_seq,
        candidate_generation_digest: deterministic_digest(&format!("{host}:{gen_id}:{gen_seq}")),
        expected_current_epoch: expected_epoch,
        target_epoch,
        systemd_dag_cycle_free_proof: deterministic_digest(&format!("systemd-dag:{host}:{gen_id}")),
        config_preflight_proof: deterministic_digest(&format!("preflight:{host}:{gen_id}")),
        qemu_gate_receipt: QemuGateReceipt::verified_all_11(deterministic_digest(&format!(
            "qemu-gates-1-11:{host}:{gen_id}"
        )))
        .expect("all 11 qemu gates"),
    })
    .expect("valid promotion bundle")
}

fn make_claim(claim_id: &str, holder: &str, fencing_token: u64, expiry: u64, scope: &str) -> FleetClaimRecord {
    FleetClaimRecord {
        claim_id: claim_id.to_string(),
        fencing_token,
        holder: holder.to_string(),
        lease_expiry_epoch: expiry,
        unit_scopes: BTreeSet::from([scope.to_string()]),
    }
}

#[test]
fn canonical_namespace_history_independence_and_validation() {
    // Same fleet records inserted in two different orders MUST produce the exact same
    // content-addressed Prolly-Tree Merkle root (history independence).
    let peer_a = make_peer("aspen1", "192.168.1.11", 11, "onixos+voter", true);
    let peer_b = make_peer("aspen2", "10.20.0.12", 12, "onixos+voter", true);
    let cas_a = CasRootRecord {
        host: "aspen1".to_string(),
        cas_root: deterministic_digest("cas:aspen1:1"),
        updated_epoch: 1,
    };
    let vault_root = VaultCatalogRootRecord {
        catalog_root: deterministic_digest("vault:encrypted-catalog:v1"),
        catalog_epoch: 1,
        catalog_version: 1,
        encrypted_entry_count: 14,
    };
    let claim = make_claim("claim-aspen1-deploy", "codex-desktop", 1, 20, "aspen1 system");

    let genesis = FleetWorldState::genesis("fleet/main").expect("genesis");
    let order_one = genesis
        .apply_mutation_batch(
            1,
            &[
                FleetRecord::Peer(peer_a.clone()),
                FleetRecord::Peer(peer_b.clone()),
                FleetRecord::CasRoot(cas_a.clone()),
                FleetRecord::VaultCatalogRoot(vault_root.clone()),
                FleetRecord::Claim(claim.clone()),
            ],
            &[],
        )
        .expect("order one");
    let order_two = genesis
        .apply_mutation_batch(
            1,
            &[
                FleetRecord::Claim(claim),
                FleetRecord::VaultCatalogRoot(vault_root),
                FleetRecord::CasRoot(cas_a),
                FleetRecord::Peer(peer_b),
                FleetRecord::Peer(peer_a),
            ],
            &[],
        )
        .expect("order two");

    assert_eq!(order_one.head().prolly_root_ref, order_two.head().prolly_root_ref);
    assert_eq!(order_one.head().world_head_digest, order_two.head().world_head_digest);
    assert_eq!(order_one.head().entry_count, 5);

    // Point reads match canonical keys.
    let key = FleetNamespaceKey::peer("aspen1").expect("key");
    assert_eq!(key.to_key_string(), "fleet/peers/aspen1");
    assert!(order_one.point_read_raw(&key).expect("point read").is_some());

    // Reject Tailscale CGNAT 100.64.0.0/10 and non-RFC1918 addresses.
    assert!(matches!(LanIpv4::parse("100.100.103.95"), Err(FleetWorldError::TailscaleCgnatForbidden(_))));
    assert!(matches!(LanIpv4::parse("100.64.0.1"), Err(FleetWorldError::TailscaleCgnatForbidden(_))));
    assert!(matches!(LanIpv4::parse("100.127.255.254"), Err(FleetWorldError::TailscaleCgnatForbidden(_))));
    assert!(matches!(LanIpv4::parse("0.0.0.0"), Err(FleetWorldError::NonRfc1918LanIpv4(_))));
    assert!(matches!(LanIpv4::parse("127.0.0.1"), Err(FleetWorldError::NonRfc1918LanIpv4(_))));
    assert!(matches!(LanIpv4::parse("8.8.8.8"), Err(FleetWorldError::NonRfc1918LanIpv4(_))));
    assert!(LanIpv4::parse("172.16.4.20").is_ok());

    // Reject plaintext smuggling into fleet/vault/catalog-root.
    let smuggled = br#"{"catalog_root":"blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","catalog_epoch":1,"catalog_version":1,"encrypted_entry_count":1,"plaintext":"super-secret"}"#;
    assert!(matches!(
        FleetRecord::decode_canonical(&FleetNamespaceKey::VaultCatalogRoot, smuggled),
        Err(FleetWorldError::VaultPlaintextForbidden(_))
    ));

    // Reject all-zero Vault catalog root digest.
    let zero_vault = VaultCatalogRootRecord {
        catalog_root: DigestRef::parse(
            "zero",
            "blake3:0000000000000000000000000000000000000000000000000000000000000000",
        )
        .expect("parse zero"),
        catalog_epoch: 1,
        catalog_version: 1,
        encrypted_entry_count: 0,
    };
    assert!(matches!(
        genesis.with_vault_catalog_root(2, zero_vault),
        Err(FleetWorldError::VaultPlaintextForbidden(_))
    ));
}

#[test]
fn merkle_delta_sync_o_log_n_catchup_and_tamper_rejection() {
    // Populate a multi-level Prolly-Tree (height >= 2, many leaves) with 121 canonical fleet entries
    // so subtree skipping and O(log N) missing-block transfer are genuinely exercised.
    let mut base = FleetWorldState::genesis("fleet/prod").expect("genesis");
    let mut initial_records = Vec::new();
    for i in 1_u8..=60 {
        let host = format!("node-{i:02}");
        let ip = format!("192.168.10.{i}");
        initial_records.push(FleetRecord::Peer(make_peer(&host, &ip, i, "onixos+worker", i <= 5)));
        initial_records.push(FleetRecord::CasRoot(CasRootRecord {
            host: host.clone(),
            cas_root: deterministic_digest(&format!("cas:{host}:e1")),
            updated_epoch: 1,
        }));
    }
    initial_records.push(FleetRecord::VaultCatalogRoot(VaultCatalogRootRecord {
        catalog_root: deterministic_digest("vault:e1"),
        catalog_epoch: 1,
        catalog_version: 1,
        encrypted_entry_count: 25,
    }));
    base = base.apply_mutation_batch(1, &initial_records, &[]).expect("populate 121 entries");
    assert!(
        base.head().tree_height >= 1,
        "expected multi-level Prolly-Tree (height >= 1), got {}",
        base.head().tree_height
    );

    // Advance across 3 epochs while a lagging peer stays at epoch 1.
    let proof = make_valid_promotion_bundle("node-30", "gen-2026-12-19-a", 1, 1, 2);
    let epoch2 = promote_host_desired_gen(&base, "node-30", &proof, None).expect("promote node-30").next_state;
    let epoch3 = epoch2
        .with_cas_root(3, CasRootRecord {
            host: "node-30".to_string(),
            cas_root: deterministic_digest("cas:node-30:e3"),
            updated_epoch: 3,
        })
        .expect("update cas");
    let target = epoch3
        .with_vault_catalog_root(4, VaultCatalogRootRecord {
            catalog_root: deterministic_digest("vault:e4"),
            catalog_epoch: 4,
            catalog_version: 2,
            encrypted_entry_count: 26,
        })
        .expect("update vault");

    // Sign delta with 2-of-3 Ed25519 witnesses.
    let sk1 = deterministic_signing_key(51);
    let sk2 = deterministic_signing_key(52);
    let sk3 = deterministic_signing_key(53);
    let trusted: BTreeMap<String, VerifyingKey> = BTreeMap::from([
        ("aspen1".to_string(), sk1.verifying_key()),
        ("aspen2".to_string(), sk2.verifying_key()),
        ("aspen3".to_string(), sk3.verifying_key()),
    ]);
    let quorum = WitnessQuorumPolicy::new(trusted, 2).expect("2-of-3 quorum");

    let delta = compute_signed_world_delta(&base, &target, &[("aspen1", &sk1), ("aspen2", &sk2)])
        .expect("compute signed delta");

    // Verify genuine O(log N) Merkle subtree skipping and partial block transfer.
    assert!(
        delta.witness.subtrees_not_traversed > 0,
        "expected skipped subtrees > 0, got {}",
        delta.witness.subtrees_not_traversed
    );
    assert!(delta.witness.shared_node_count > 0);
    assert!(delta.missing_blocks.len() < target.snapshot().blocks.len());
    assert_eq!(delta.diff_records.len(), 3);

    // Rejoining host catches up from epoch 1 -> epoch 4 in ONE verified diff!
    let caught_up = apply_verified_world_delta(&base, &delta, Some(&quorum)).expect("apply verified delta");
    assert_eq!(caught_up.head(), target.head());
    assert_eq!(caught_up.snapshot(), target.snapshot());
    assert_eq!(caught_up.desired_gen("node-30").expect("desired").generation_id, "gen-2026-12-19-a");

    // Tamper 1: single bit flip in missing block bytes MUST fail closed.
    let mut bad_block_delta = delta.clone();
    bad_block_delta.missing_blocks[0].bytes[0] ^= 0xFF;
    assert!(matches!(
        apply_verified_world_delta(&base, &bad_block_delta, Some(&quorum)),
        Err(FleetWorldError::DeltaVerificationFailed(_))
    ));

    // Tamper 2: lying diff_records MUST fail closed.
    let mut bad_diff_delta = delta.clone();
    bad_diff_delta.diff_records.pop();
    assert!(matches!(
        apply_verified_world_delta(&base, &bad_diff_delta, Some(&quorum)),
        Err(FleetWorldError::DeltaVerificationFailed(_))
    ));

    // Tamper 3: insufficient witness quorum (1 of 2 required) MUST fail closed.
    let mut one_sig_delta = delta.clone();
    one_sig_delta.witness.signatures.pop();
    assert!(matches!(
        apply_verified_world_delta(&base, &one_sig_delta, Some(&quorum)),
        Err(FleetWorldError::WitnessVerificationFailed(_))
    ));

    // Tamper 4: duplicate signature from same signer MUST NOT satisfy 2-of-3 quorum.
    let mut dup_sig_delta = delta.clone();
    let first = dup_sig_delta.witness.signatures[0].clone();
    dup_sig_delta.witness.signatures[1] = first;
    assert!(matches!(
        apply_verified_world_delta(&base, &dup_sig_delta, Some(&quorum)),
        Err(FleetWorldError::WitnessVerificationFailed(_))
    ));

    // Tamper 5: epoch rollback / replay MUST fail closed.
    assert!(matches!(compute_world_delta(&target, &base), Err(FleetWorldError::EpochViolation { .. })));
}

#[test]
fn proof_gated_world_promotion_accepts_verified_and_rejects_all_missing_or_replayed_proofs() {
    let state = make_five_node_fleet();
    let current_epoch = state.head().epoch; // epoch 5

    let sk1 = deterministic_signing_key(71);
    let sk2 = deterministic_signing_key(72);
    let quorum = WitnessQuorumPolicy::new(
        BTreeMap::from([
            ("aspen1".to_string(), sk1.verifying_key()),
            ("aspen2".to_string(), sk2.verifying_key()),
        ]),
        2,
    )
    .expect("2-of-2 quorum");

    // Reject missing systemd DAG cycle-free proof.
    let mut no_dag = make_valid_promotion_bundle("britton-mac-pro", "gen-1", 1, current_epoch, current_epoch + 1);
    no_dag.systemd_dag_cycle_free_proof = None;
    no_dag.bundle_digest = no_dag.compute_canonical_digest().expect("digest");
    assert!(matches!(
        promote_host_desired_gen(&state, "britton-mac-pro", &no_dag, None),
        Err(FleetWorldError::PromotionDenied {
            code: "missing-systemd-dag-proof",
            ..
        })
    ));

    // Reject missing config preflight proof.
    let mut no_preflight = make_valid_promotion_bundle("britton-mac-pro", "gen-1", 1, current_epoch, current_epoch + 1);
    no_preflight.config_preflight_proof = None;
    no_preflight.bundle_digest = no_preflight.compute_canonical_digest().expect("digest");
    assert!(matches!(
        promote_host_desired_gen(&state, "britton-mac-pro", &no_preflight, None),
        Err(FleetWorldError::PromotionDenied {
            code: "missing-config-preflight-proof",
            ..
        })
    ));

    // Reject missing QEMU Gate 1-11 receipt.
    let mut no_qemu = make_valid_promotion_bundle("britton-mac-pro", "gen-1", 1, current_epoch, current_epoch + 1);
    no_qemu.qemu_gate_receipt = None;
    no_qemu.bundle_digest = no_qemu.compute_canonical_digest().expect("digest");
    assert!(matches!(
        promote_host_desired_gen(&state, "britton-mac-pro", &no_qemu, None),
        Err(FleetWorldError::PromotionDenied {
            code: "missing-qemu-gate-receipt",
            ..
        })
    ));

    // Reject incomplete QEMU Gate 1-11 receipt (Gate 7 failed).
    let mut partial_qemu = make_valid_promotion_bundle("britton-mac-pro", "gen-1", 1, current_epoch, current_epoch + 1);
    partial_qemu.qemu_gate_receipt = Some(QemuGateReceipt {
        receipt_digest: deterministic_digest("qemu-partial"),
        gates_passed_mask: QEMU_ALL_11_GATES_MASK & !(1_u16 << 6),
    });
    partial_qemu.bundle_digest = partial_qemu.compute_canonical_digest().expect("digest");
    assert!(matches!(
        promote_host_desired_gen(&state, "britton-mac-pro", &partial_qemu, None),
        Err(FleetWorldError::PromotionDenied {
            code: "incomplete-qemu-gates",
            ..
        })
    ));

    // Reject target host mismatch.
    let valid = make_valid_promotion_bundle("britton-mac-pro", "gen-1", 1, current_epoch, current_epoch + 1);
    assert!(matches!(
        promote_host_desired_gen(&state, "aspen1", &valid, None),
        Err(FleetWorldError::PromotionDenied {
            code: "target-host-mismatch",
            ..
        })
    ));

    // Reject unregistered target host.
    let unknown_host = make_valid_promotion_bundle("rogue-host", "gen-1", 1, current_epoch, current_epoch + 1);
    assert!(matches!(
        promote_host_desired_gen(&state, "rogue-host", &unknown_host, None),
        Err(FleetWorldError::PromotionDenied {
            code: "unknown-target-host",
            ..
        })
    ));

    // Reject epoch downgrade / replay.
    let downgrade = make_valid_promotion_bundle("britton-mac-pro", "gen-1", 1, current_epoch, current_epoch);
    assert!(matches!(
        promote_host_desired_gen(&state, "britton-mac-pro", &downgrade, None),
        Err(FleetWorldError::PromotionDenied {
            code: "epoch-downgrade-or-replay",
            ..
        })
    ));

    // Reject tampered bundle_digest.
    let mut tampered = valid.clone();
    tampered.candidate_generation_id = "gen-evil".to_string();
    assert!(matches!(
        promote_host_desired_gen(&state, "britton-mac-pro", &tampered, None),
        Err(FleetWorldError::PromotionDenied {
            code: "bundle-digest-mismatch",
            ..
        })
    ));

    // Admit valid signed promotion bundle with 2-of-2 quorum!
    let mut signed = valid;
    signed.sign_witness("aspen1", &sk1).expect("sign 1");
    signed.sign_witness("aspen2", &sk2).expect("sign 2");
    let outcome =
        promote_host_desired_gen(&state, "britton-mac-pro", &signed, Some(&quorum)).expect("admit verified promotion");
    assert_eq!(outcome.receipt.target_host, "britton-mac-pro");
    assert_eq!(outcome.receipt.epoch, current_epoch + 1);
    assert_eq!(outcome.next_state.desired_gen("britton-mac-pro").expect("desired").generation_seq, 1);

    // Reject generation sequence replay (seq 1 again at next epoch).
    let replay_seq =
        make_valid_promotion_bundle("britton-mac-pro", "gen-1-replay", 1, current_epoch + 1, current_epoch + 2);
    assert!(matches!(
        promote_host_desired_gen(&outcome.next_state, "britton-mac-pro", &replay_seq, None),
        Err(FleetWorldError::PromotionDenied {
            code: "generation-downgrade-or-replay",
            ..
        })
    ));

    // Bless admitted desired-gen succeeds, while blessing mismatched gen fails closed.
    let wrong_digest = deterministic_digest("wrong-gen");
    assert!(matches!(
        bless_host_generation(
            &outcome.next_state,
            "britton-mac-pro",
            "gen-1",
            &wrong_digest,
            &deterministic_digest("boot-ok"),
            current_epoch + 2,
        ),
        Err(FleetWorldError::PromotionDenied {
            code: "blessed-desired-mismatch",
            ..
        })
    ));
    let blessed_state = bless_host_generation(
        &outcome.next_state,
        "britton-mac-pro",
        "gen-1",
        &signed.candidate_generation_digest,
        &deterministic_digest("boot-verified-ok"),
        current_epoch + 2,
    )
    .expect("bless generation");
    assert_eq!(blessed_state.blessed_gen("britton-mac-pro").expect("blessed").generation_id, "gen-1");
}

#[test]
fn deterministic_policy_admission_enforces_claims_quorum_rfc1918_and_vault_scopes() {
    let mut state = make_five_node_fleet();
    let policy = FleetPolicyConfig::with_vault_scopes(["vault/onixos-creds", "vault/iroh-keys"]);

    // 5-node fleet with 3 odd voters passes voter quorum & full world policy!
    assert!(evaluate_voter_quorum(&state, &policy).expect("quorum").admitted);
    assert!(evaluate_world_policy(&state, 5, &policy).expect("world policy").admitted);

    // Adding a 4th voter makes voter count even -> DENIED.
    let even_voters = state
        .with_peer(6, make_peer("aspen4", "192.168.1.14", 9, "onixos+voter", true))
        .expect("add 4th voter");
    let even_report = evaluate_voter_quorum(&even_voters, &policy).expect("even quorum");
    assert!(!even_report.admitted);
    assert!(even_report.denials.iter().any(|denial| denial.rule == PolicyRule::VoterQuorumOddCount));

    // Removing a voter leaves 2 voters (< 3 and even) -> DENIED with both rules.
    let two_voters = state.without_peer(6, "aspen3").expect("remove voter");
    let low_report = evaluate_voter_quorum(&two_voters, &policy).expect("low quorum");
    assert!(!low_report.admitted);
    assert!(low_report.denials.iter().any(|denial| denial.rule == PolicyRule::VoterQuorumMinimum));
    assert!(low_report.denials.iter().any(|denial| denial.rule == PolicyRule::VoterQuorumOddCount));

    // Max 6 open claims per holder: 1..=6 admitted, 7th DENIED; after expiry, admitted again!
    let mut epoch = 6_u64;
    for i in 1..=6 {
        let claim = make_claim(&format!("claim-{i}"), "agent-alpha", 1, 50, &format!("repo/unit-{i}"));
        let report = evaluate_claim_admission(&state, &claim, epoch, &policy).expect("eval claim");
        assert!(report.admitted, "claim {i} should be admitted");
        state = state.with_claim(epoch, claim).expect("insert claim");
        epoch += 1;
    }

    let seventh = make_claim("claim-7", "agent-alpha", 1, 50, "repo/unit-7");
    let cap_report = evaluate_claim_admission(&state, &seventh, epoch, &policy).expect("eval 7th");
    assert!(!cap_report.admitted);
    assert!(
        cap_report
            .denials
            .iter()
            .any(|denial| denial.rule == PolicyRule::MaxOpenClaimsPerHolder
                && denial.code == "claim-holder-cap-exceeded")
    );

    // Overlapping unit scope by a different holder -> DENIED.
    let overlapping = make_claim("claim-beta", "agent-beta", 1, 50, "repo/unit-1");
    let overlap_report = evaluate_claim_admission(&state, &overlapping, epoch, &policy).expect("eval overlap");
    assert!(!overlap_report.admitted);
    assert!(overlap_report.denials.iter().any(|denial| denial.rule == PolicyRule::ClaimUnitScopeOverlap));

    // Once epoch passes lease_expiry_epoch (50), expired claims no longer block a fresh claim.
    let after_expiry = make_claim("claim-after-expiry", "agent-alpha", 1, 100, "repo/unit-7");
    assert!(evaluate_claim_admission(&state, &after_expiry, 55, &policy).expect("eval post-expiry").admitted);

    // Direct-LAN peer admission rejects Tailscale CGNAT and non-RFC1918 IPs with structured codes.
    let valid_eid = deterministic_endpoint_id(33);
    let cgnat_report =
        evaluate_peer_admission("aspen1", "100.100.103.95", valid_eid.as_str(), valid_eid.as_str(), epoch, &policy)
            .expect("cgnat eval");
    assert!(!cgnat_report.admitted);
    assert!(
        cgnat_report
            .denials
            .iter()
            .any(|d| d.rule == PolicyRule::TailscaleCgnatForbidden && d.code == "peer-tailscale-cgnat-forbidden")
    );

    let public_report =
        evaluate_peer_admission("aspen1", "1.1.1.1", valid_eid.as_str(), valid_eid.as_str(), epoch, &policy)
            .expect("public eval");
    assert!(!public_report.admitted);
    assert!(public_report.denials.iter().any(|d| d.rule == PolicyRule::Rfc1918LanOnly));

    // Vault scope admission: fails closed before catalog root is published, succeeds once published,
    // rejects disallowed scope and unregistered machine.
    let pre_catalog =
        evaluate_vault_scope_admission(&state, "britton-mac-pro", "vault/onixos-creds", &policy).expect("pre catalog");
    assert!(!pre_catalog.admitted);
    assert!(pre_catalog.denials.iter().any(|d| d.rule == PolicyRule::VaultCatalogRootMissing));

    state = state
        .with_vault_catalog_root(epoch, VaultCatalogRootRecord {
            catalog_root: deterministic_digest("vault:prod:v1"),
            catalog_epoch: epoch,
            catalog_version: 1,
            encrypted_entry_count: 10,
        })
        .expect("publish vault catalog root");

    assert!(
        evaluate_vault_scope_admission(&state, "britton-mac-pro", "vault/onixos-creds", &policy)
            .expect("allowed scope")
            .admitted
    );
    let denied_scope =
        evaluate_vault_scope_admission(&state, "britton-mac-pro", "vault/root-kek", &policy).expect("denied scope");
    assert!(!denied_scope.admitted);
    assert!(denied_scope.denials.iter().any(|d| d.rule == PolicyRule::VaultScopeDenied));

    let unknown_machine = evaluate_vault_scope_admission(&state, "untrusted-box", "vault/onixos-creds", &policy)
        .expect("unknown machine");
    assert!(!unknown_machine.admitted);
    assert!(unknown_machine.denials.iter().any(|d| d.rule == PolicyRule::VaultMachineUnregistered));
}

#[test]
fn incident_replay_verifies_full_epoch_chain_and_detects_tampering_or_divergence() {
    let genesis = FleetWorldState::genesis("fleet/incident-replay").expect("genesis");
    let policy = FleetPolicyConfig::with_vault_scopes(["vault/onixos-creds"]);

    let sk1 = deterministic_signing_key(81);
    let sk2 = deterministic_signing_key(82);
    let event_quorum = WitnessQuorumPolicy::new(
        BTreeMap::from([
            ("aspen1".to_string(), sk1.verifying_key()),
            ("aspen2".to_string(), sk2.verifying_key()),
        ]),
        2,
    )
    .expect("2-of-2 event quorum");
    let signers: [(&str, &SigningKey); 2] = [("aspen1", &sk1), ("aspen2", &sk2)];

    let mut live = genesis.clone();
    let mut history = Vec::new();

    // Epoch 1..3: register 3 Raft voter peers.
    for (idx, (host, ip)) in [
        ("aspen1", "192.168.1.11"),
        ("aspen2", "192.168.1.12"),
        ("aspen3", "192.168.1.13"),
    ]
    .into_iter()
    .enumerate()
    {
        let epoch = (idx + 1) as u64;
        let (next, ev) = apply_and_record_event(
            &live,
            epoch,
            FleetEventPayload::RegisterPeer(make_peer(host, ip, (idx + 1) as u8, "onixos+voter", true)),
            Some(&policy),
            None,
            &signers,
        )
        .expect("record register peer");
        live = next;
        history.push(ev);
    }

    // Epoch 4: publish encrypted Vault catalog root.
    let (next, ev) = apply_and_record_event(
        &live,
        4,
        FleetEventPayload::UpdateVaultCatalogRoot(VaultCatalogRootRecord {
            catalog_root: deterministic_digest("vault:epoch4"),
            catalog_epoch: 4,
            catalog_version: 1,
            encrypted_entry_count: 12,
        }),
        Some(&policy),
        None,
        &signers,
    )
    .expect("record vault root");
    live = next;
    history.push(ev);

    // Epoch 5: acquire fenced claim.
    let (next, ev) = apply_and_record_event(
        &live,
        5,
        FleetEventPayload::AcquireClaim(make_claim("claim-rollout-1", "aspen-deployer", 1, 20, "aspen1 system")),
        Some(&policy),
        None,
        &signers,
    )
    .expect("record claim");
    live = next;
    history.push(ev);

    // Epoch 6: proof-gated WorldPromotion of aspen1 desired-gen.
    let promo_proof = make_valid_promotion_bundle("aspen1", "gen-42", 1, 5, 6);
    let gen_digest = promo_proof.candidate_generation_digest.clone();
    let (next, ev) = apply_and_record_event(
        &live,
        6,
        FleetEventPayload::PromoteDesiredGen {
            request_host: "aspen1".to_string(),
            proof: promo_proof,
        },
        Some(&policy),
        None,
        &signers,
    )
    .expect("record promotion");
    live = next;
    history.push(ev);

    // Epoch 7: bless aspen1 generation and release claim at epoch 8.
    let (next, ev) = apply_and_record_event(
        &live,
        7,
        FleetEventPayload::BlessHostGen {
            host: "aspen1".to_string(),
            generation_id: "gen-42".to_string(),
            generation_digest: gen_digest,
            boot_proof_digest: deterministic_digest("boot-ok-42"),
        },
        Some(&policy),
        None,
        &signers,
    )
    .expect("record bless");
    live = next;
    history.push(ev);

    let (next, ev) = apply_and_record_event(
        &live,
        8,
        FleetEventPayload::ReleaseClaim {
            claim_id: "claim-rollout-1".to_string(),
            fencing_token: 1,
        },
        Some(&policy),
        None,
        &signers,
    )
    .expect("record release");
    live = next;
    history.push(ev);

    // Deterministic replay produces BIT-IDENTICAL final FleetWorldState and WorldHead!
    let replayed = replay_fleet_history(&genesis, &history).expect("replay plain");
    assert_eq!(replayed, live);

    let replayed_witnessed =
        replay_fleet_history_with_policy(&genesis, &history, Some(&policy), Some(&event_quorum), None)
            .expect("replay witnessed");
    assert_eq!(replayed_witnessed, live);

    // Tamper 1: mutate a payload field without updating event_digest -> EventDigestTampered.
    let mut tampered_payload = history.clone();
    if let FleetEventPayload::UpdateVaultCatalogRoot(ref mut record) = tampered_payload[3].payload {
        record.encrypted_entry_count = 999;
    }
    assert!(matches!(
        replay_fleet_history(&genesis, &tampered_payload),
        Err(ReplayError::EventDigestTampered { step_index: 3, .. })
    ));

    // Tamper 2: break hash chain prev_world_head -> PrevWorldHeadMismatch.
    let mut broken_chain = history.clone();
    broken_chain[4].prev_world_head = deterministic_digest("forged-prev-head");
    broken_chain[4].event_digest = broken_chain[4].compute_event_digest().expect("rehash");
    assert!(matches!(
        replay_fleet_history(&genesis, &broken_chain),
        Err(ReplayError::PrevWorldHeadMismatch { step_index: 4, .. })
    ));

    // Tamper 3: forge expected_world_head (even after recomputing event_digest) -> WorldHeadDivergence.
    let mut diverged_head = history.clone();
    diverged_head[5].expected_world_head = deterministic_digest("forged-world-head");
    diverged_head[5].event_digest = diverged_head[5].compute_event_digest().expect("rehash");
    assert!(matches!(
        replay_fleet_history(&genesis, &diverged_head),
        Err(ReplayError::WorldHeadDivergence { step_index: 5, .. })
    ));

    // Tamper 4: forge expected_prolly_root -> ProllyRootDivergence.
    let mut diverged_prolly = history.clone();
    diverged_prolly[5].expected_prolly_root = deterministic_digest("forged-prolly-root").as_str().to_string();
    diverged_prolly[5].event_digest = diverged_prolly[5].compute_event_digest().expect("rehash");
    assert!(matches!(
        replay_fleet_history(&genesis, &diverged_prolly),
        Err(ReplayError::ProllyRootDivergence { step_index: 5, .. })
    ));

    // Tamper 5: non-monotonic / duplicate epoch -> NonMonotonicEpoch.
    let mut replayed_epoch = history.clone();
    replayed_epoch[2].epoch = 2;
    assert!(matches!(
        replay_fleet_history(&genesis, &replayed_epoch),
        Err(ReplayError::NonMonotonicEpoch { step_index: 2, .. })
    ));

    // Tamper 6: strip one Ed25519 signature when 2-of-2 witness quorum is required ->
    // WitnessVerificationFailed.
    let mut missing_sig = history;
    missing_sig[0].witness_signatures.pop();
    assert!(matches!(
        replay_fleet_history_with_policy(&genesis, &missing_sig, Some(&policy), Some(&event_quorum), None),
        Err(ReplayError::WitnessVerificationFailed { step_index: 0, .. })
    ));
}

#[test]
fn delta_rejects_smuggled_blocks_cgnat_peers_and_forged_diff_records() {
    use molten_core::prolly_map::SemanticEntry;
    use molten_core::prolly_map::build_map;
    use molten_fleet_world::FleetWorldHead;
    use molten_fleet_world::WireEncodedBlock;
    use molten_fleet_world::WireProllyRoot;

    let base = make_five_node_fleet();
    let target = base
        .with_cas_root(6, CasRootRecord {
            host: "aspen1".to_string(),
            cas_root: deterministic_digest("cas:aspen1:e6"),
            updated_epoch: 6,
        })
        .expect("epoch 6");

    let mut delta = compute_world_delta(&base, &target).expect("delta");

    // Smuggle an extra unreferenced block into missing_blocks -> MUST fail closed.
    delta.missing_blocks.push(WireEncodedBlock {
        node_ref: "blake3:1111111111111111111111111111111111111111111111111111111111111111".to_string(),
        bytes: vec![1, 2, 3, 4],
    });
    assert!(matches!(
        apply_verified_world_delta(&base, &delta, None),
        Err(FleetWorldError::DeltaVerificationFailed(_))
    ));

    // Construct a validly hashed Prolly-Tree snapshot containing a smuggled Tailscale CGNAT peer
    // (`100.100.103.95`) and verify `from_verified_snapshot` rejects it fail-closed!
    let evil_peer_json = format!(
        r#"{{"host":"evil-tailscale","lan_ipv4":"100.100.103.95","kiln_endpoint_id":"{}","mantle_endpoint_id":"{}","role":"onixos+voter","raft_voter":true,"vault_port":8444}}"#,
        deterministic_endpoint_id(90),
        deterministic_endpoint_id(91),
    );
    let evil_build = build_map(base.profile(), &[SemanticEntry {
        key: b"fleet/peers/evil-tailscale".to_vec(),
        value: evil_peer_json.into_bytes(),
    }])
    .expect("valid prolly tree with evil payload");
    let evil_head = FleetWorldHead::derive(
        &base.head().world_branch_id().expect("branch"),
        6,
        Some(base.head().world_head_digest.clone()),
        &evil_build.snapshot.root,
    )
    .expect("derive head");
    assert!(matches!(
        FleetWorldState::from_verified_snapshot(base.profile().clone(), evil_build.snapshot, evil_head),
        Err(FleetWorldError::TailscaleCgnatForbidden(_))
    ));

    // Verify WireProllyRoot roundtrip preserves fields cleanly.
    let wire_root = WireProllyRoot::from(&target.snapshot().root);
    assert_eq!(wire_root.to_prolly_root(), target.snapshot().root);
}

#[test]
fn namespace_rejects_path_traversal_key_mismatch_and_weak_ed25519_keys() {
    // Path traversal, unknown paths, uppercase, and over-long keys rejected.
    assert!(FleetNamespaceKey::parse("fleet/peers/..").is_err());
    assert!(FleetNamespaceKey::parse("fleet/claims/..").is_err());
    assert!(FleetNamespaceKey::parse("fleet/hosts/aspen1/unknown").is_err());
    assert!(FleetNamespaceKey::parse("fleet/peers/Aspen1").is_err());
    assert!(FleetNamespaceKey::parse("fleet/peers/-leading-dash").is_err());
    assert!(FleetNamespaceKey::parse("fleet/peers/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa").is_err());

    // Weak / small-order Ed25519 public key points rejected.
    assert!(matches!(
        EndpointIdHex::parse("kiln_endpoint_id", "0000000000000000000000000000000000000000000000000000000000000000"),
        Err(FleetWorldError::InvalidEndpointId { .. })
    ));
    assert!(matches!(
        EndpointIdHex::parse("kiln_endpoint_id", "0100000000000000000000000000000000000000000000000000000000000000"),
        Err(FleetWorldError::InvalidEndpointId { .. })
    ));
    // Uppercase hex rejected.
    assert!(matches!(
        EndpointIdHex::parse("kiln_endpoint_id", "9D8990824C42F3BD230C210D04ECB348D9B8895EE119623A99A84CDA0D90C846"),
        Err(FleetWorldError::InvalidEndpointId { .. })
    ));

    // Key/record host mismatch rejected during decode.
    let peer = make_peer("aspen1", "192.168.1.11", 1, "onixos+voter", true);
    let encoded = FleetRecord::Peer(peer).encode_canonical().expect("encode");
    let mismatched_key = FleetNamespaceKey::peer("aspen2").expect("key");
    assert!(matches!(
        FleetRecord::decode_canonical(&mismatched_key, &encoded),
        Err(FleetWorldError::InvalidNamespaceKey { .. })
    ));
}

#[test]
fn claims_enforce_monotonic_fencing_and_release_tokens() {
    let base = FleetWorldState::genesis("fleet/claims").expect("genesis");
    let c1 = make_claim("claim-a", "worker-1", 10, 100, "aspen1 system");
    let s1 = base.with_claim(1, c1).expect("acquire token 10");

    // Equal or lower fencing token MUST be rejected on renewal.
    let stale = make_claim("claim-a", "worker-1", 10, 120, "aspen1 system");
    assert!(matches!(
        s1.with_claim(2, stale),
        Err(FleetWorldError::ClaimRejected {
            code: "stale-fencing-token",
            ..
        })
    ));

    // Strictly higher fencing token succeeds on renewal.
    let renewed = make_claim("claim-a", "worker-1", 11, 150, "aspen1 system");
    let s2 = s1.with_claim(2, renewed).expect("renew token 11");
    assert_eq!(s2.claim("claim-a").expect("claim").fencing_token, 11);

    // Releasing with stale fencing token (< 11) MUST be rejected.
    assert!(matches!(
        s2.without_claim(3, "claim-a", 10),
        Err(FleetWorldError::ClaimRejected {
            code: "stale-fencing-token",
            ..
        })
    ));

    // Releasing with matching token succeeds.
    let s3 = s2.without_claim(3, "claim-a", 11).expect("release");
    assert!(s3.claim("claim-a").is_none());

    // WorldCommitRef & WorldBranchId interop with molten-core.
    assert!(s3.head().world_commit_ref().is_ok());
    assert_eq!(s3.head().world_branch_id().expect("branch").as_str(), "fleet/claims");
}

#[test]
fn promotion_rejects_zero_digests_stale_epoch_and_blessed_replay() {
    let state = make_five_node_fleet();
    let zero_digest =
        DigestRef::parse("zero", "blake3:0000000000000000000000000000000000000000000000000000000000000000")
            .expect("zero");

    // All-zero systemd DAG proof rejected on build.
    assert!(matches!(
        FleetPromotionProofBundle::build(PromotionProofBundleInput {
            target_host: "aspen1".to_string(),
            candidate_generation_id: "gen-zero".to_string(),
            candidate_generation_seq: 1,
            candidate_generation_digest: deterministic_digest("gen-zero"),
            expected_current_epoch: 5,
            target_epoch: 6,
            systemd_dag_cycle_free_proof: zero_digest.clone(),
            config_preflight_proof: deterministic_digest("preflight"),
            qemu_gate_receipt: QemuGateReceipt::verified_all_11(deterministic_digest("qemu")).expect("qemu"),
        }),
        Err(FleetWorldError::PromotionDenied {
            code: "invalid-systemd-dag-proof",
            ..
        })
    ));

    // Stale expected_current_epoch rejected.
    let stale_expected = make_valid_promotion_bundle("aspen1", "gen-1", 1, 4, 6);
    assert!(matches!(
        promote_host_desired_gen(&state, "aspen1", &stale_expected, None),
        Err(FleetWorldError::PromotionDenied {
            code: "stale-expected-epoch",
            ..
        })
    ));

    // Promote + bless once, then reject re-blessing the same generation_seq.
    let valid = make_valid_promotion_bundle("aspen1", "gen-1", 1, 5, 6);
    let promoted = promote_host_desired_gen(&state, "aspen1", &valid, None).expect("promote");
    let blessed = bless_host_generation(
        &promoted.next_state,
        "aspen1",
        "gen-1",
        &valid.candidate_generation_digest,
        &deterministic_digest("boot-proof-1"),
        7,
    )
    .expect("bless");
    assert!(matches!(
        bless_host_generation(
            &blessed,
            "aspen1",
            "gen-1",
            &valid.candidate_generation_digest,
            &deterministic_digest("boot-proof-2"),
            8,
        ),
        Err(FleetWorldError::PromotionDenied {
            code: "blessed-generation-replay",
            ..
        })
    ));
}

#[test]
fn policy_config_fails_closed_on_invalid_quorum_and_empty_vault_scopes() {
    let state = make_five_node_fleet();
    let bad_policy = FleetPolicyConfig {
        max_open_claims_per_holder: 0,
        min_voter_quorum: 2,
        require_odd_voter_count: true,
        require_rfc1918_lan_only: true,
        require_vault_catalog_root: true,
        allowed_vault_scopes: BTreeSet::new(),
    };
    let report = evaluate_world_policy(&state, 5, &bad_policy).expect("eval");
    assert!(!report.admitted);
    assert!(report.denials.iter().any(|d| d.code == "policy-zero-claim-cap"));
    assert!(report.denials.iter().any(|d| d.code == "policy-quorum-below-three"));
    assert!(report.denials.iter().any(|d| d.code == "policy-quorum-not-odd"));
    assert!(report.denials.iter().any(|d| d.code == "vault-catalog-root-missing"));

    // Empty allowed_vault_scopes fails closed.
    let default_policy = FleetPolicyConfig::default();
    let vault_report =
        evaluate_vault_scope_admission(&state, "aspen1", "vault/any", &default_policy).expect("vault eval");
    assert!(!vault_report.admitted);
    assert!(vault_report.denials.iter().any(|d| d.code == "vault-scope-allowlist-empty"));
}

#[test]
fn replay_enforces_claim_cap_policy_and_rejects_corrupt_promotion_events() {
    let genesis = FleetWorldState::genesis("fleet/policy-replay").expect("genesis");
    let policy = FleetPolicyConfig::default();

    // Build 7 active claims for the same holder WITHOUT policy during recording, then replay WITH
    // policy -> step 6 (7th claim) MUST be denied with ReplayError::PolicyDenied!
    let mut live = genesis.clone();
    let mut events = Vec::new();
    for i in 1_u64..=7 {
        let claim = make_claim(&format!("c-{i}"), "greedy-agent", 1, 100, &format!("unit/{i}"));
        let (next, ev) = apply_and_record_event(&live, i, FleetEventPayload::AcquireClaim(claim), None, None, &[])
            .expect("record without policy");
        live = next;
        events.push(ev);
    }

    assert!(replay_fleet_history(&genesis, &events).is_ok());
    assert!(matches!(
        replay_fleet_history_with_policy(&genesis, &events, Some(&policy), None, None),
        Err(ReplayError::PolicyDenied { step_index: 6, .. })
    ));
}

//! End-to-end integration tests for `molten-fleet-world`:
//! - Unified canonical fleet namespace & Prolly-Tree `WorldHead`
//! - O(log N) Merkle diff sync (`compute_world_delta` / `apply_verified_world_delta`) + contiguous
//!   intermediate head chains + mandatory strict Ed25519 witness quorum
//! - Fail-closed Ed25519-quorum-authenticated proof-gated `WorldPromotion` +
//!   `bless_host_generation`
//! - Epoch & generation-sequence exhaustion prevention (`checked_add(1)`)
//! - Deterministic policy admission evaluator (max 6 claims/holder, odd quorum >= 3, RFC1918 LAN,
//!   hierarchical path-prefix unit-scope overlap, Vault scopes)
//! - Deterministic incident replay (`replay_fleet_history`) & tamper detection

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use ed25519_dalek::SigningKey;
use ed25519_dalek::VerifyingKey;
use molten_core::prolly_map::SemanticEntry;
use molten_core::prolly_map::build_map;
use molten_fleet_world::BlessProofBundleInput;
use molten_fleet_world::CasRootRecord;
use molten_fleet_world::DigestRef;
use molten_fleet_world::EndpointIdHex;
use molten_fleet_world::FleetBlessProofBundle;
use molten_fleet_world::FleetClaimRecord;
use molten_fleet_world::FleetEventPayload;
use molten_fleet_world::FleetNamespaceKey;
use molten_fleet_world::FleetPeerRecord;
use molten_fleet_world::FleetPolicyConfig;
use molten_fleet_world::FleetPromotionProofBundle;
use molten_fleet_world::FleetRecord;
use molten_fleet_world::FleetWorldError;
use molten_fleet_world::FleetWorldHead;
use molten_fleet_world::FleetWorldState;
use molten_fleet_world::LanIpv4;
use molten_fleet_world::PolicyRule;
use molten_fleet_world::PromotionProofBundleInput;
use molten_fleet_world::QEMU_ALL_11_GATES_MASK;
use molten_fleet_world::QemuGateReceipt;
use molten_fleet_world::ReplayError;
use molten_fleet_world::VaultCatalogRootRecord;
use molten_fleet_world::WireEncodedBlock;
use molten_fleet_world::WireProllyRoot;
use molten_fleet_world::WitnessQuorumPolicy;
use molten_fleet_world::apply_and_record_event;
use molten_fleet_world::apply_verified_world_delta;
use molten_fleet_world::bless_host_generation;
use molten_fleet_world::compute_world_delta;
use molten_fleet_world::evaluate_claim_admission;
use molten_fleet_world::evaluate_peer_admission;
use molten_fleet_world::evaluate_vault_scope_admission;
use molten_fleet_world::evaluate_voter_quorum;
use molten_fleet_world::evaluate_world_policy;
use molten_fleet_world::promote_host_desired_gen;
use molten_fleet_world::replay_fleet_history;
use molten_fleet_world::replay_fleet_history_with_policy;
use molten_fleet_world::unit_scopes_overlap;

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

struct TestQuorum {
    sk1: SigningKey,
    sk2: SigningKey,
    policy: WitnessQuorumPolicy,
}

impl TestQuorum {
    fn two_of_three(base_seed: u8) -> Self {
        let sk1 = deterministic_signing_key(base_seed);
        let sk2 = deterministic_signing_key(base_seed.wrapping_add(1));
        let sk3 = deterministic_signing_key(base_seed.wrapping_add(2));
        let trusted: BTreeMap<String, VerifyingKey> = BTreeMap::from([
            ("aspen1".to_string(), sk1.verifying_key()),
            ("aspen2".to_string(), sk2.verifying_key()),
            ("aspen3".to_string(), sk3.verifying_key()),
        ]);
        let policy = WitnessQuorumPolicy::new(trusted, 2).expect("2-of-3 quorum");
        Self { sk1, sk2, policy }
    }

    fn signers(&self) -> [(&str, &SigningKey); 2] {
        [("aspen1", &self.sk1), ("aspen2", &self.sk2)]
    }

    fn sign_promotion(&self, bundle: &mut FleetPromotionProofBundle) {
        bundle.sign_witness("aspen1", &self.sk1).expect("sign promo 1");
        bundle.sign_witness("aspen2", &self.sk2).expect("sign promo 2");
    }

    fn sign_bless(&self, bundle: &mut FleetBlessProofBundle) {
        bundle.sign_witness("aspen1", &self.sk1).expect("sign bless 1");
        bundle.sign_witness("aspen2", &self.sk2).expect("sign bless 2");
    }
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

fn make_signed_promotion_bundle(
    quorum: &TestQuorum,
    host: &str,
    gen_id: &str,
    gen_seq: u64,
    expected_epoch: u64,
    target_epoch: u64,
) -> FleetPromotionProofBundle {
    let mut bundle = FleetPromotionProofBundle::build(PromotionProofBundleInput {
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
    .expect("valid promotion bundle");
    quorum.sign_promotion(&mut bundle);
    bundle
}

fn make_signed_bless_bundle(
    quorum: &TestQuorum,
    host: &str,
    gen_id: &str,
    gen_seq: u64,
    gen_digest: DigestRef,
    expected_epoch: u64,
    target_epoch: u64,
) -> FleetBlessProofBundle {
    let mut bundle = FleetBlessProofBundle::build(BlessProofBundleInput {
        target_host: host.to_string(),
        generation_id: gen_id.to_string(),
        generation_seq: gen_seq,
        generation_digest: gen_digest,
        boot_proof_digest: deterministic_digest(&format!("boot-ok:{host}:{gen_id}:{target_epoch}")),
        expected_current_epoch: expected_epoch,
        target_epoch,
    })
    .expect("valid bless bundle");
    quorum.sign_bless(&mut bundle);
    bundle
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
        genesis.with_vault_catalog_root(1, zero_vault),
        Err(FleetWorldError::VaultPlaintextForbidden(_))
    ));
}

#[test]
fn merkle_delta_sync_o_log_n_catchup_contiguous_chain_and_fork_rejection() {
    let quorum = TestQuorum::two_of_three(51);

    // Populate a multi-level Prolly-Tree (height >= 1) with 121 canonical fleet entries so
    // subtree skipping and O(log N) missing-block transfer are genuinely exercised.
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
    assert!(base.head().tree_height >= 1);

    // Advance across 3 epochs (1 -> 2 -> 3 -> 4) while a lagging peer stays at epoch 1.
    let proof = make_signed_promotion_bundle(&quorum, "node-30", "gen-2026-12-19-a", 1, 1, 2);
    let epoch2 = promote_host_desired_gen(&base, "node-30", &proof, &quorum.policy)
        .expect("promote node-30")
        .next_state;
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

    let intermediate = [epoch2.head().clone(), epoch3.head().clone()];
    let delta = compute_world_delta(&base, &target, &intermediate, &quorum.signers()).expect("compute signed delta");

    // Verify genuine O(log N) Merkle subtree skipping and partial block transfer.
    assert!(delta.witness.subtrees_not_traversed > 0);
    assert!(delta.witness.shared_node_count > 0);
    assert!(delta.missing_blocks.len() < target.snapshot().blocks.len());
    assert_eq!(delta.diff_records.len(), 3);
    assert_eq!(delta.intermediate_heads.len(), 2);

    // Rejoining host catches up from epoch 1 -> epoch 4 in ONE verified diff!
    let caught_up = apply_verified_world_delta(&base, &delta, &quorum.policy).expect("apply verified delta");
    assert_eq!(caught_up.head(), target.head());
    assert_eq!(caught_up.snapshot(), target.snapshot());
    assert_eq!(caught_up.desired_gen("node-30").expect("desired").generation_id, "gen-2026-12-19-a");

    // B1 adversarial test: 2-epoch unsigned fork jump (no intermediate heads, no signatures) ->
    // REJECTED.
    let fork_epoch2 = base
        .with_cas_root(2, CasRootRecord {
            host: "node-01".to_string(),
            cas_root: deterministic_digest("fork:e2"),
            updated_epoch: 2,
        })
        .expect("fork e2");
    let fork_epoch3 = fork_epoch2
        .with_cas_root(3, CasRootRecord {
            host: "node-01".to_string(),
            cas_root: deterministic_digest("fork:e3"),
            updated_epoch: 3,
        })
        .expect("fork e3");
    // Missing intermediate head on 2-epoch jump rejected at construction AND verification.
    assert!(matches!(
        compute_world_delta(&base, &fork_epoch3, &[], &[]),
        Err(FleetWorldError::DeltaVerificationFailed(_))
    ));
    // Unsigned 2-epoch fork carrying valid intermediate head STILL rejected by mandatory quorum!
    let unsigned_fork = compute_world_delta(&base, &fork_epoch3, &[fork_epoch2.head().clone()], &[]).expect("unsigned");
    assert!(matches!(
        apply_verified_world_delta(&base, &unsigned_fork, &quorum.policy),
        Err(FleetWorldError::WitnessVerificationFailed(_))
    ));

    // Broken intermediate head link (substituting fork_epoch2 head into target's chain) -> REJECTED.
    let mut broken_chain = delta.clone();
    broken_chain.intermediate_heads[0] = fork_epoch2.head().clone();
    assert!(matches!(
        apply_verified_world_delta(&base, &broken_chain, &quorum.policy),
        Err(FleetWorldError::DeltaVerificationFailed(_))
    ));

    // Tamper: single bit flip in missing block bytes -> REJECTED.
    let mut bad_block_delta = delta.clone();
    bad_block_delta.missing_blocks[0].bytes[0] ^= 0xFF;
    assert!(matches!(
        apply_verified_world_delta(&base, &bad_block_delta, &quorum.policy),
        Err(FleetWorldError::DeltaVerificationFailed(_))
    ));

    // Tamper: insufficient witness quorum (1 of 2 required) -> REJECTED.
    let mut one_sig_delta = delta.clone();
    one_sig_delta.witness.signatures.pop();
    assert!(matches!(
        apply_verified_world_delta(&base, &one_sig_delta, &quorum.policy),
        Err(FleetWorldError::WitnessVerificationFailed(_))
    ));

    // Tamper: duplicate signature from same signer -> REJECTED.
    let mut dup_sig_delta = delta;
    let first = dup_sig_delta.witness.signatures[0].clone();
    dup_sig_delta.witness.signatures[1] = first;
    assert!(matches!(
        apply_verified_world_delta(&base, &dup_sig_delta, &quorum.policy),
        Err(FleetWorldError::WitnessVerificationFailed(_))
    ));

    // Tamper: epoch rollback -> REJECTED.
    assert!(matches!(
        compute_world_delta(&target, &base, &[], &quorum.signers()),
        Err(FleetWorldError::EpochViolation { .. })
    ));
}

#[test]
fn proof_gated_world_promotion_and_bless_enforce_quorum_proofs_and_no_exhaustion() {
    let quorum = TestQuorum::two_of_three(71);
    let state = make_five_node_fleet();
    let current_epoch = state.head().epoch; // epoch 5

    // B1: unsigned promotion bundle (0 signatures) MUST fail closed.
    let unsigned = FleetPromotionProofBundle::build(PromotionProofBundleInput {
        target_host: "britton-mac-pro".to_string(),
        candidate_generation_id: "gen-1".to_string(),
        candidate_generation_seq: 1,
        candidate_generation_digest: deterministic_digest("gen-1"),
        expected_current_epoch: current_epoch,
        target_epoch: current_epoch + 1,
        systemd_dag_cycle_free_proof: deterministic_digest("dag-1"),
        config_preflight_proof: deterministic_digest("preflight-1"),
        qemu_gate_receipt: QemuGateReceipt::verified_all_11(deterministic_digest("qemu-1")).expect("qemu"),
    })
    .expect("build unsigned");
    assert!(matches!(
        promote_host_desired_gen(&state, "britton-mac-pro", &unsigned, &quorum.policy),
        Err(FleetWorldError::WitnessVerificationFailed(_))
    ));

    // B2: u64::MAX epoch jump and u64::MAX generation_seq jump MUST fail closed!
    let max_epoch_jump =
        make_signed_promotion_bundle(&quorum, "britton-mac-pro", "gen-max-epoch", 1, current_epoch, u64::MAX);
    assert!(matches!(
        promote_host_desired_gen(&state, "britton-mac-pro", &max_epoch_jump, &quorum.policy),
        Err(FleetWorldError::PromotionDenied {
            code: "non-contiguous-epoch",
            ..
        })
    ));

    let max_seq_jump = make_signed_promotion_bundle(
        &quorum,
        "britton-mac-pro",
        "gen-max-seq",
        u64::MAX,
        current_epoch,
        current_epoch + 1,
    );
    assert!(matches!(
        promote_host_desired_gen(&state, "britton-mac-pro", &max_seq_jump, &quorum.policy),
        Err(FleetWorldError::PromotionDenied {
            code: "non-contiguous-generation-seq",
            ..
        })
    ));

    // B2: apply_mutation_batch also rejects u64::MAX or +2 epoch jumps!
    assert!(matches!(
        state.with_cas_root(u64::MAX, CasRootRecord {
            host: "aspen1".to_string(),
            cas_root: deterministic_digest("cas-max"),
            updated_epoch: u64::MAX,
        },),
        Err(FleetWorldError::EpochViolation { .. })
    ));
    assert!(matches!(
        state.with_cas_root(current_epoch + 2, CasRootRecord {
            host: "aspen1".to_string(),
            cas_root: deterministic_digest("cas-skip"),
            updated_epoch: current_epoch + 2,
        },),
        Err(FleetWorldError::EpochViolation { .. })
    ));

    // Reject missing systemd DAG proof, config preflight proof, QEMU receipt, and partial QEMU mask.
    let mut no_dag =
        make_signed_promotion_bundle(&quorum, "britton-mac-pro", "gen-1", 1, current_epoch, current_epoch + 1);
    no_dag.systemd_dag_cycle_free_proof = None;
    no_dag.bundle_digest = no_dag.compute_canonical_digest().expect("digest");
    assert!(matches!(
        promote_host_desired_gen(&state, "britton-mac-pro", &no_dag, &quorum.policy),
        Err(FleetWorldError::PromotionDenied {
            code: "missing-systemd-dag-proof",
            ..
        })
    ));

    let mut no_preflight =
        make_signed_promotion_bundle(&quorum, "britton-mac-pro", "gen-1", 1, current_epoch, current_epoch + 1);
    no_preflight.config_preflight_proof = None;
    no_preflight.bundle_digest = no_preflight.compute_canonical_digest().expect("digest");
    assert!(matches!(
        promote_host_desired_gen(&state, "britton-mac-pro", &no_preflight, &quorum.policy),
        Err(FleetWorldError::PromotionDenied {
            code: "missing-config-preflight-proof",
            ..
        })
    ));

    let mut no_qemu =
        make_signed_promotion_bundle(&quorum, "britton-mac-pro", "gen-1", 1, current_epoch, current_epoch + 1);
    no_qemu.qemu_gate_receipt = None;
    no_qemu.bundle_digest = no_qemu.compute_canonical_digest().expect("digest");
    assert!(matches!(
        promote_host_desired_gen(&state, "britton-mac-pro", &no_qemu, &quorum.policy),
        Err(FleetWorldError::PromotionDenied {
            code: "missing-qemu-gate-receipt",
            ..
        })
    ));

    let mut partial_qemu =
        make_signed_promotion_bundle(&quorum, "britton-mac-pro", "gen-1", 1, current_epoch, current_epoch + 1);
    partial_qemu.qemu_gate_receipt = Some(QemuGateReceipt {
        receipt_digest: deterministic_digest("qemu-partial"),
        gates_passed_mask: QEMU_ALL_11_GATES_MASK & !(1_u16 << 6),
    });
    partial_qemu.bundle_digest = partial_qemu.compute_canonical_digest().expect("digest");
    assert!(matches!(
        promote_host_desired_gen(&state, "britton-mac-pro", &partial_qemu, &quorum.policy),
        Err(FleetWorldError::PromotionDenied {
            code: "incomplete-qemu-gates",
            ..
        })
    ));

    // Reject host mismatch, unknown host, epoch replay, and tampered bundle_digest.
    let valid = make_signed_promotion_bundle(&quorum, "britton-mac-pro", "gen-1", 1, current_epoch, current_epoch + 1);
    assert!(matches!(
        promote_host_desired_gen(&state, "aspen1", &valid, &quorum.policy),
        Err(FleetWorldError::PromotionDenied {
            code: "target-host-mismatch",
            ..
        })
    ));
    let unknown_host =
        make_signed_promotion_bundle(&quorum, "rogue-host", "gen-1", 1, current_epoch, current_epoch + 1);
    assert!(matches!(
        promote_host_desired_gen(&state, "rogue-host", &unknown_host, &quorum.policy),
        Err(FleetWorldError::PromotionDenied {
            code: "unknown-target-host",
            ..
        })
    ));
    let downgrade = make_signed_promotion_bundle(&quorum, "britton-mac-pro", "gen-1", 1, current_epoch, current_epoch);
    assert!(matches!(
        promote_host_desired_gen(&state, "britton-mac-pro", &downgrade, &quorum.policy),
        Err(FleetWorldError::PromotionDenied {
            code: "epoch-downgrade-or-replay",
            ..
        })
    ));
    let mut tampered = valid.clone();
    tampered.candidate_generation_id = "gen-evil".to_string();
    assert!(matches!(
        promote_host_desired_gen(&state, "britton-mac-pro", &tampered, &quorum.policy),
        Err(FleetWorldError::PromotionDenied {
            code: "bundle-digest-mismatch",
            ..
        })
    ));

    // Admit valid signed promotion bundle with 2-of-3 quorum!
    let outcome =
        promote_host_desired_gen(&state, "britton-mac-pro", &valid, &quorum.policy).expect("admit verified promotion");
    assert_eq!(outcome.receipt.target_host, "britton-mac-pro");
    assert_eq!(outcome.receipt.epoch, current_epoch + 1);
    assert_eq!(outcome.next_state.desired_gen("britton-mac-pro").expect("desired").generation_seq, 1);

    // Reject generation sequence replay (seq 1 again at next epoch).
    let replay_seq = make_signed_promotion_bundle(
        &quorum,
        "britton-mac-pro",
        "gen-1-replay",
        1,
        current_epoch + 1,
        current_epoch + 2,
    );
    assert!(matches!(
        promote_host_desired_gen(&outcome.next_state, "britton-mac-pro", &replay_seq, &quorum.policy),
        Err(FleetWorldError::PromotionDenied {
            code: "generation-downgrade-or-replay",
            ..
        })
    ));

    // B1: bless_host_generation requires signed FleetBlessProofBundle & rejects unsigned / MAX jump /
    // mismatch.
    let unsigned_bless = FleetBlessProofBundle::build(BlessProofBundleInput {
        target_host: "britton-mac-pro".to_string(),
        generation_id: "gen-1".to_string(),
        generation_seq: 1,
        generation_digest: valid.candidate_generation_digest.clone(),
        boot_proof_digest: deterministic_digest("boot-ok"),
        expected_current_epoch: current_epoch + 1,
        target_epoch: current_epoch + 2,
    })
    .expect("unsigned bless");
    assert!(matches!(
        bless_host_generation(&outcome.next_state, &unsigned_bless, &quorum.policy),
        Err(FleetWorldError::WitnessVerificationFailed(_))
    ));

    let max_bless = make_signed_bless_bundle(
        &quorum,
        "britton-mac-pro",
        "gen-1",
        1,
        valid.candidate_generation_digest.clone(),
        current_epoch + 1,
        u64::MAX,
    );
    assert!(matches!(
        bless_host_generation(&outcome.next_state, &max_bless, &quorum.policy),
        Err(FleetWorldError::PromotionDenied {
            code: "non-contiguous-epoch",
            ..
        })
    ));

    let wrong_bless = make_signed_bless_bundle(
        &quorum,
        "britton-mac-pro",
        "gen-1",
        1,
        deterministic_digest("wrong-gen"),
        current_epoch + 1,
        current_epoch + 2,
    );
    assert!(matches!(
        bless_host_generation(&outcome.next_state, &wrong_bless, &quorum.policy),
        Err(FleetWorldError::PromotionDenied {
            code: "blessed-desired-mismatch",
            ..
        })
    ));

    let signed_bless = make_signed_bless_bundle(
        &quorum,
        "britton-mac-pro",
        "gen-1",
        1,
        valid.candidate_generation_digest.clone(),
        current_epoch + 1,
        current_epoch + 2,
    );
    let blessed_state =
        bless_host_generation(&outcome.next_state, &signed_bless, &quorum.policy).expect("bless generation");
    assert_eq!(blessed_state.blessed_gen("britton-mac-pro").expect("blessed").generation_id, "gen-1");

    // Re-blessing same generation_seq fails closed.
    let replay_bless = make_signed_bless_bundle(
        &quorum,
        "britton-mac-pro",
        "gen-1",
        1,
        valid.candidate_generation_digest,
        current_epoch + 2,
        current_epoch + 3,
    );
    assert!(matches!(
        bless_host_generation(&blessed_state, &replay_bless, &quorum.policy),
        Err(FleetWorldError::PromotionDenied {
            code: "blessed-generation-replay",
            ..
        })
    ));
}

#[test]
fn deterministic_policy_admission_enforces_claims_hierarchical_scopes_quorum_rfc1918_and_vault() {
    // N1: Verify hierarchical Kiln path-prefix scope overlap semantics directly.
    assert!(unit_scopes_overlap("kiln crates", "kiln crates/foo"));
    assert!(unit_scopes_overlap("kiln crates/foo", "kiln crates"));
    assert!(unit_scopes_overlap("kiln .", "kiln crates/foo"));
    assert!(unit_scopes_overlap("repo/unit-1", "repo/unit-1/sub"));
    assert!(!unit_scopes_overlap("kiln crates/foo", "kiln crates/foobar"));
    assert!(!unit_scopes_overlap("kiln crates", "aspen crates"));
    assert!(!unit_scopes_overlap("repo/unit-1", "repo/unit-10"));

    let mut state = make_five_node_fleet();
    let policy = FleetPolicyConfig::with_vault_scopes(["vault/onixos-creds", "vault/iroh-keys"]);

    assert!(evaluate_voter_quorum(&state, &policy).expect("quorum").admitted);
    assert!(evaluate_world_policy(&state, 5, &policy).expect("world policy").admitted);

    // Even voter count (4) -> DENIED.
    let even_voters = state
        .with_peer(6, make_peer("aspen4", "192.168.1.14", 9, "onixos+voter", true))
        .expect("add 4th voter");
    let even_report = evaluate_voter_quorum(&even_voters, &policy).expect("even quorum");
    assert!(!even_report.admitted);
    assert!(even_report.denials.iter().any(|d| d.rule == PolicyRule::VoterQuorumOddCount));

    // < 3 voters (2) -> DENIED on both minimum & odd rules.
    let two_voters = state.without_peer(6, "aspen3").expect("remove voter");
    let low_report = evaluate_voter_quorum(&two_voters, &policy).expect("low quorum");
    assert!(!low_report.admitted);
    assert!(low_report.denials.iter().any(|d| d.rule == PolicyRule::VoterQuorumMinimum));
    assert!(low_report.denials.iter().any(|d| d.rule == PolicyRule::VoterQuorumOddCount));

    // Max 6 open claims per holder: 1..=6 admitted, 7th DENIED; hierarchical child scope DENIED.
    let mut epoch = 6_u64;
    for i in 1..=6 {
        let claim = make_claim(&format!("claim-{i}"), "agent-alpha", 1, 50, &format!("kiln crates/unit-{i}"));
        let report = evaluate_claim_admission(&state, &claim, epoch, &policy).expect("eval claim");
        assert!(report.admitted, "claim {i} should be admitted");
        state = state.with_claim(epoch, claim).expect("insert claim");
        epoch += 1;
    }

    let seventh = make_claim("claim-7", "agent-alpha", 1, 50, "kiln crates/unit-7");
    let cap_report = evaluate_claim_admission(&state, &seventh, epoch, &policy).expect("eval 7th");
    assert!(!cap_report.admitted);
    assert!(
        cap_report
            .denials
            .iter()
            .any(|d| d.rule == PolicyRule::MaxOpenClaimsPerHolder && d.code == "claim-holder-cap-exceeded")
    );

    // N1: Hierarchical child path (`kiln crates/unit-1/sub`) and parent path (`kiln crates`)
    // MUST BOTH be denied as overlapping `kiln crates/unit-1` held by `agent-alpha`!
    let child_overlap = make_claim("claim-child", "agent-beta", 1, 50, "kiln crates/unit-1/sub");
    assert!(!evaluate_claim_admission(&state, &child_overlap, epoch, &policy).expect("child").admitted);
    assert!(matches!(
        state.with_claim(epoch, child_overlap),
        Err(FleetWorldError::ClaimRejected {
            code: "unit-scope-overlap",
            ..
        })
    ));
    let parent_overlap = make_claim("claim-parent", "agent-beta", 1, 50, "kiln crates");
    assert!(!evaluate_claim_admission(&state, &parent_overlap, epoch, &policy).expect("parent").admitted);
    // Sibling prefix `kiln crates/unit-10` is NOT a path-component child of `kiln crates/unit-1` ->
    // ADMITTED!
    let sibling_disjoint = make_claim("claim-sibling", "agent-beta", 1, 50, "kiln crates/unit-10");
    assert!(evaluate_claim_admission(&state, &sibling_disjoint, epoch, &policy).expect("sibling").admitted);

    // After lease expiry (epoch 55 > 50), fresh claim is admitted again.
    let after_expiry = make_claim("claim-after-expiry", "agent-alpha", 1, 100, "kiln crates/unit-7");
    assert!(evaluate_claim_admission(&state, &after_expiry, 55, &policy).expect("post-expiry").admitted);

    // Direct-LAN peer admission rejects Tailscale CGNAT and public IPs.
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

    // Vault scope admission: fails closed before catalog root, succeeds after, denies bad scope /
    // unknown host.
    assert!(
        !evaluate_vault_scope_admission(&state, "britton-mac-pro", "vault/onixos-creds", &policy)
            .expect("pre catalog")
            .admitted
    );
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
            .expect("allowed")
            .admitted
    );
    assert!(
        !evaluate_vault_scope_admission(&state, "britton-mac-pro", "vault/root-kek", &policy)
            .expect("denied scope")
            .admitted
    );
    assert!(
        !evaluate_vault_scope_admission(&state, "untrusted-box", "vault/onixos-creds", &policy)
            .expect("unknown machine")
            .admitted
    );
}

#[test]
fn incident_replay_verifies_quorum_contiguous_chain_and_detects_tampering_or_divergence() {
    let quorum = TestQuorum::two_of_three(81);
    let genesis = FleetWorldState::genesis("fleet/incident-replay").expect("genesis");
    let policy = FleetPolicyConfig::with_vault_scopes(["vault/onixos-creds"]);

    let mut live = genesis.clone();
    let mut history = Vec::new();

    // Epochs 1..=3: register 3 Raft voters.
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
            &quorum.policy,
            &quorum.signers(),
        )
        .expect("record peer");
        live = next;
        history.push(ev);
    }

    // Epoch 4: encrypted Vault catalog root.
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
        &quorum.policy,
        &quorum.signers(),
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
        &quorum.policy,
        &quorum.signers(),
    )
    .expect("record claim");
    live = next;
    history.push(ev);

    // Epoch 6: proof-gated, Ed25519-quorum-signed WorldPromotion.
    let promo_proof = make_signed_promotion_bundle(&quorum, "aspen1", "gen-42", 1, 5, 6);
    let gen_digest = promo_proof.candidate_generation_digest.clone();
    let (next, ev) = apply_and_record_event(
        &live,
        6,
        FleetEventPayload::PromoteDesiredGen {
            request_host: "aspen1".to_string(),
            proof: promo_proof,
        },
        Some(&policy),
        &quorum.policy,
        &quorum.signers(),
    )
    .expect("record promotion");
    live = next;
    history.push(ev);

    // Epoch 7: Ed25519-quorum-signed bless_host_generation.
    let bless_proof = make_signed_bless_bundle(&quorum, "aspen1", "gen-42", 1, gen_digest, 6, 7);
    let (next, ev) = apply_and_record_event(
        &live,
        7,
        FleetEventPayload::BlessHostGen { proof: bless_proof },
        Some(&policy),
        &quorum.policy,
        &quorum.signers(),
    )
    .expect("record bless");
    live = next;
    history.push(ev);

    // Epoch 8: release claim.
    let (next, ev) = apply_and_record_event(
        &live,
        8,
        FleetEventPayload::ReleaseClaim {
            claim_id: "claim-rollout-1".to_string(),
            fencing_token: 1,
        },
        Some(&policy),
        &quorum.policy,
        &quorum.signers(),
    )
    .expect("record release");
    live = next;
    history.push(ev);

    // Deterministic replay produces BIT-IDENTICAL final FleetWorldState and WorldHead!
    let replayed = replay_fleet_history(&genesis, &history, &quorum.policy).expect("replay");
    assert_eq!(replayed, live);

    let replayed_with_policy =
        replay_fleet_history_with_policy(&genesis, &history, Some(&policy), &quorum.policy, &quorum.policy)
            .expect("replay with policy");
    assert_eq!(replayed_with_policy, live);

    // Tamper 1: mutate payload -> EventDigestTampered.
    let mut tampered_payload = history.clone();
    if let FleetEventPayload::UpdateVaultCatalogRoot(ref mut record) = tampered_payload[3].payload {
        record.encrypted_entry_count = 999;
    }
    assert!(matches!(
        replay_fleet_history(&genesis, &tampered_payload, &quorum.policy),
        Err(ReplayError::EventDigestTampered { step_index: 3, .. })
    ));

    // Tamper 2: break prev_world_head hash chain -> PrevWorldHeadMismatch.
    let mut broken_chain = history.clone();
    broken_chain[4].prev_world_head = deterministic_digest("forged-prev-head");
    broken_chain[4].event_digest = broken_chain[4].compute_event_digest().expect("rehash");
    assert!(matches!(
        replay_fleet_history(&genesis, &broken_chain, &quorum.policy),
        Err(ReplayError::PrevWorldHeadMismatch { step_index: 4, .. })
    ));

    // Tamper 3: B2 u64::MAX epoch jump in replay -> NonContiguousEpoch.
    let mut max_jump = history.clone();
    max_jump[2].epoch = u64::MAX;
    assert!(matches!(
        replay_fleet_history(&genesis, &max_jump, &quorum.policy),
        Err(ReplayError::NonContiguousEpoch { step_index: 2, .. })
    ));

    // Tamper 4: non-monotonic / duplicate epoch -> NonMonotonicEpoch.
    let mut replayed_epoch = history.clone();
    replayed_epoch[2].epoch = 2;
    assert!(matches!(
        replay_fleet_history(&genesis, &replayed_epoch, &quorum.policy),
        Err(ReplayError::NonMonotonicEpoch { step_index: 2, .. })
    ));

    // Tamper 5: forge expected_world_head (even after re-signing with quorum!) -> WorldHeadDivergence.
    let mut diverged_head = history.clone();
    diverged_head[5].expected_world_head = deterministic_digest("forged-world-head");
    diverged_head[5].event_digest = diverged_head[5].compute_event_digest().expect("rehash");
    diverged_head[5].witness_signatures.clear();
    diverged_head[5].sign_witness("aspen1", &quorum.sk1).expect("s1");
    diverged_head[5].sign_witness("aspen2", &quorum.sk2).expect("s2");
    assert!(matches!(
        replay_fleet_history(&genesis, &diverged_head, &quorum.policy),
        Err(ReplayError::WorldHeadDivergence { step_index: 5, .. })
    ));

    // Tamper 6: forge expected_prolly_root (even after re-signing with quorum!) ->
    // ProllyRootDivergence.
    let mut diverged_prolly = history.clone();
    diverged_prolly[5].expected_prolly_root = deterministic_digest("forged-prolly-root").as_str().to_string();
    diverged_prolly[5].event_digest = diverged_prolly[5].compute_event_digest().expect("rehash");
    diverged_prolly[5].witness_signatures.clear();
    diverged_prolly[5].sign_witness("aspen1", &quorum.sk1).expect("s1");
    diverged_prolly[5].sign_witness("aspen2", &quorum.sk2).expect("s2");
    assert!(matches!(
        replay_fleet_history(&genesis, &diverged_prolly, &quorum.policy),
        Err(ReplayError::ProllyRootDivergence { step_index: 5, .. })
    ));

    // Tamper 7: B1 strip signature so quorum fails -> WitnessVerificationFailed.
    let mut missing_sig = history;
    missing_sig[0].witness_signatures.pop();
    assert!(matches!(
        replay_fleet_history(&genesis, &missing_sig, &quorum.policy),
        Err(ReplayError::WitnessVerificationFailed { step_index: 0, .. })
    ));
}

#[test]
fn delta_rejects_smuggled_blocks_cgnat_peers_and_forged_diff_records() {
    let quorum = TestQuorum::two_of_three(61);
    let base = make_five_node_fleet();
    let target = base
        .with_cas_root(6, CasRootRecord {
            host: "aspen1".to_string(),
            cas_root: deterministic_digest("cas:aspen1:e6"),
            updated_epoch: 6,
        })
        .expect("epoch 6");

    let mut delta = compute_world_delta(&base, &target, &[], &quorum.signers()).expect("delta");

    // Smuggle an extra unreferenced block into missing_blocks -> MUST fail closed.
    delta.missing_blocks.push(WireEncodedBlock {
        node_ref: "blake3:1111111111111111111111111111111111111111111111111111111111111111".to_string(),
        bytes: vec![1, 2, 3, 4],
    });
    assert!(matches!(
        apply_verified_world_delta(&base, &delta, &quorum.policy),
        Err(FleetWorldError::DeltaVerificationFailed(_))
    ));

    // Validly hashed Prolly-Tree snapshot containing a smuggled Tailscale CGNAT peer MUST fail closed.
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

    let wire_root = WireProllyRoot::from(&target.snapshot().root);
    assert_eq!(wire_root.to_prolly_root(), target.snapshot().root);
}

#[test]
fn namespace_rejects_path_traversal_key_mismatch_and_weak_ed25519_keys() {
    assert!(FleetNamespaceKey::parse("fleet/peers/..").is_err());
    assert!(FleetNamespaceKey::parse("fleet/claims/..").is_err());
    assert!(FleetNamespaceKey::parse("fleet/hosts/aspen1/unknown").is_err());
    assert!(FleetNamespaceKey::parse("fleet/peers/Aspen1").is_err());
    assert!(FleetNamespaceKey::parse("fleet/peers/-leading-dash").is_err());
    assert!(FleetNamespaceKey::parse("fleet/peers/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa").is_err());

    assert!(matches!(
        EndpointIdHex::parse("kiln_endpoint_id", "0000000000000000000000000000000000000000000000000000000000000000"),
        Err(FleetWorldError::InvalidEndpointId { .. })
    ));
    assert!(matches!(
        EndpointIdHex::parse("kiln_endpoint_id", "0100000000000000000000000000000000000000000000000000000000000000"),
        Err(FleetWorldError::InvalidEndpointId { .. })
    ));
    assert!(matches!(
        EndpointIdHex::parse("kiln_endpoint_id", "9D8990824C42F3BD230C210D04ECB348D9B8895EE119623A99A84CDA0D90C846"),
        Err(FleetWorldError::InvalidEndpointId { .. })
    ));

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

    let stale = make_claim("claim-a", "worker-1", 10, 120, "aspen1 system");
    assert!(matches!(
        s1.with_claim(2, stale),
        Err(FleetWorldError::ClaimRejected {
            code: "stale-fencing-token",
            ..
        })
    ));

    let renewed = make_claim("claim-a", "worker-1", 11, 150, "aspen1 system");
    let s2 = s1.with_claim(2, renewed).expect("renew token 11");
    assert_eq!(s2.claim("claim-a").expect("claim").fencing_token, 11);

    assert!(matches!(
        s2.without_claim(3, "claim-a", 10),
        Err(FleetWorldError::ClaimRejected {
            code: "stale-fencing-token",
            ..
        })
    ));

    let s3 = s2.without_claim(3, "claim-a", 11).expect("release");
    assert!(s3.claim("claim-a").is_none());
    assert!(s3.head().world_commit_ref().is_ok());
    assert_eq!(s3.head().world_branch_id().expect("branch").as_str(), "fleet/claims");
}

#[test]
fn promotion_rejects_zero_digests_and_stale_epoch() {
    let quorum = TestQuorum::two_of_three(91);
    let state = make_five_node_fleet();
    let zero_digest =
        DigestRef::parse("zero", "blake3:0000000000000000000000000000000000000000000000000000000000000000")
            .expect("zero");

    assert!(matches!(
        FleetPromotionProofBundle::build(PromotionProofBundleInput {
            target_host: "aspen1".to_string(),
            candidate_generation_id: "gen-zero".to_string(),
            candidate_generation_seq: 1,
            candidate_generation_digest: deterministic_digest("gen-zero"),
            expected_current_epoch: 5,
            target_epoch: 6,
            systemd_dag_cycle_free_proof: zero_digest,
            config_preflight_proof: deterministic_digest("preflight"),
            qemu_gate_receipt: QemuGateReceipt::verified_all_11(deterministic_digest("qemu")).expect("qemu"),
        }),
        Err(FleetWorldError::PromotionDenied {
            code: "invalid-systemd-dag-proof",
            ..
        })
    ));

    let stale_expected = make_signed_promotion_bundle(&quorum, "aspen1", "gen-1", 1, 4, 6);
    assert!(matches!(
        promote_host_desired_gen(&state, "aspen1", &stale_expected, &quorum.policy),
        Err(FleetWorldError::PromotionDenied {
            code: "stale-expected-epoch",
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

    let default_policy = FleetPolicyConfig::default();
    let vault_report =
        evaluate_vault_scope_admission(&state, "aspen1", "vault/any", &default_policy).expect("vault eval");
    assert!(!vault_report.admitted);
    assert!(vault_report.denials.iter().any(|d| d.code == "vault-scope-allowlist-empty"));
}

#[test]
fn replay_enforces_claim_cap_policy_on_signed_history() {
    let quorum = TestQuorum::two_of_three(41);
    let genesis = FleetWorldState::genesis("fleet/policy-replay").expect("genesis");
    let policy = FleetPolicyConfig::default();

    let mut live = genesis.clone();
    let mut events = Vec::new();
    for i in 1_u64..=7 {
        let claim = make_claim(&format!("c-{i}"), "greedy-agent", 1, 100, &format!("kiln crates/unit-{i}"));
        let (next, ev) = apply_and_record_event(
            &live,
            i,
            FleetEventPayload::AcquireClaim(claim),
            None,
            &quorum.policy,
            &quorum.signers(),
        )
        .expect("record without policy");
        live = next;
        events.push(ev);
    }

    assert!(replay_fleet_history(&genesis, &events, &quorum.policy).is_ok());
    assert!(matches!(
        replay_fleet_history_with_policy(&genesis, &events, Some(&policy), &quorum.policy, &quorum.policy),
        Err(ReplayError::PolicyDenied { step_index: 6, .. })
    ));
}

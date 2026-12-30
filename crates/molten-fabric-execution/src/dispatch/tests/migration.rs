//! Portable snapshot and cross-ISA live migration tests.

use super::super::*;

fn make_portable_snapshot(
    actor_id: &str,
    arch: NodeArch,
    module_blake3: &str,
    committed_seq: u64,
    keys: &[&str],
    counter: u64,
) -> PortableActorSnapshotV1 {
    let mut memory = vec![0u8; WASM_PAGE_SIZE_BYTES];
    memory[0..8].copy_from_slice(&counter.to_le_bytes());
    let globals = vec![
        PortableGlobalEntry {
            name: "counter".into(),
            mutable: true,
            value: PortableGlobalValue::I64(counter as i64),
        },
        PortableGlobalEntry {
            name: "turn_count".into(),
            mutable: true,
            value: PortableGlobalValue::I64(committed_seq as i64),
        },
    ];
    let idempotency_keys = keys.iter().map(|k| (*k).to_string()).collect();
    PortableActorSnapshotV1::seal(ActorSnapshotSealInput {
        actor_id: actor_id.to_owned(),
        source_arch: arch,
        module_blake3: module_blake3.to_owned(),
        linear_memory_pages: 1,
        linear_memory: memory,
        globals_canonical: globals,
        committed_seq,
        idempotency_keys,
    })
    .unwrap()
}

fn verify_arm_dedup_and_return_transfer(
    router: &mut ClusterActorRouter,
    handler: &mut super::AccumulatorHandler,
    module_ref: &str,
) {
    // Stale x86_64 owner at epoch 1 is fenced out fail-closed.
    let p2 = 2u64.to_le_bytes();
    let stale = router.execute_on_node(&super::exec_req("actor-wasm", "aspen1", 1, "cmd-stale", &p2, 3), handler);
    assert!(matches!(
        stale,
        Err(ClusterRouterError::StalePlacementEpoch {
            presented_epoch: 1,
            current_epoch: 2,
            ..
        })
    ));

    // Retrying BOTH cmd-x86-1 and snapshot-carried cmd-wasm-internal on aarch64 deduplicates!
    let p5 = 5u64.to_le_bytes();
    let dup_x86 = router
        .execute_on_node(&super::exec_req("actor-wasm", "britton-mac-pro", 2, "cmd-x86-1", &p5, 3), handler)
        .unwrap();
    assert!(dup_x86.deduplicated);
    let dup_internal = router
        .execute_on_node(&super::exec_req("actor-wasm", "britton-mac-pro", 2, "cmd-wasm-internal", &p5, 3), handler)
        .unwrap();
    assert!(dup_internal.deduplicated);
    assert_eq!(handler.side_effects, vec!["cmd-x86-1"]);

    // Execute new command on aarch64-linux at epoch 2.
    let p7 = 7u64.to_le_bytes();
    let r2 = router
        .execute_on_node(&super::exec_req("actor-wasm", "britton-mac-pro", 2, "cmd-arm-2", &p7, 4), handler)
        .unwrap();
    assert_eq!(r2.seq, 2);
    assert_eq!(handler.side_effects, vec!["cmd-x86-1", "cmd-arm-2"]);

    // Migrate back aarch64-linux (britton-mac-pro) -> x86_64-linux (aspen2) at epoch 3.
    let snap_arm = make_portable_snapshot(
        "actor-wasm",
        NodeArch::Aarch64Linux,
        module_ref,
        2,
        &["cmd-x86-1", "cmd-wasm-internal", "cmd-arm-2"],
        22,
    );
    let receipt_to_x86 = router.migrate_actor_portable("actor-wasm", "britton-mac-pro", "aspen2", snap_arm, 5).unwrap();
    assert_eq!(receipt_to_x86.source_arch, NodeArch::Aarch64Linux);
    assert_eq!(receipt_to_x86.target_arch, NodeArch::X86_64Linux);
    assert_eq!(receipt_to_x86.new_epoch, 3);
    assert_eq!(router.migration_receipts().len(), 2);

    // Retrying cmd-arm-2 on aspen2 deduplicates cleanly with zero duplicate side effects.
    let dup_arm = router
        .execute_on_node(&super::exec_req("actor-wasm", "aspen2", 3, "cmd-arm-2", &p7, 6), handler)
        .unwrap();
    assert!(dup_arm.deduplicated);
    assert_eq!(handler.side_effects, vec!["cmd-x86-1", "cmd-arm-2"]);
}

#[test]
fn cross_isa_portable_transfer_fences_epochs_preserves_idempotency_and_emits_receipts() {
    let mut router = ClusterActorRouter::new(20).unwrap();
    router.register_node_with_arch("aspen1", NodeArch::X86_64Linux);
    router.register_node_with_arch("britton-mac-pro", NodeArch::Aarch64Linux);
    router.register_node_with_arch("aspen2", NodeArch::X86_64Linux);
    assert_eq!(router.node_arch("aspen1"), Some(NodeArch::X86_64Linux));
    assert_eq!(router.node_arch("britton-mac-pro"), Some(NodeArch::Aarch64Linux));

    let module_ref = super::super::digest::blake3_ref(b"canonical-wasm-actor-module-v1");
    let lease1 = router.place_actor("actor-wasm", "aspen1", 10u64.to_le_bytes().to_vec(), 0).unwrap();
    assert_eq!(lease1.placement_epoch, 1);
    router.pin_actor_module("actor-wasm", &module_ref).unwrap();

    let mut handler = super::AccumulatorHandler::default();
    let p5 = 5u64.to_le_bytes();
    let r1 = router
        .execute_on_node(&super::exec_req("actor-wasm", "aspen1", 1, "cmd-x86-1", &p5, 1), &mut handler)
        .unwrap();
    assert_eq!(r1.seq, 1);
    assert_eq!(handler.side_effects, vec!["cmd-x86-1"]);

    // Live cross-ISA migration: x86_64-linux (aspen1) -> aarch64-linux (britton-mac-pro).
    let snap_x86 = make_portable_snapshot(
        "actor-wasm",
        NodeArch::X86_64Linux,
        &module_ref,
        1,
        &["cmd-x86-1", "cmd-wasm-internal"],
        15,
    );
    let receipt_to_arm = router.migrate_actor_portable("actor-wasm", "aspen1", "britton-mac-pro", snap_x86, 2).unwrap();
    assert_eq!(receipt_to_arm.schema, CROSS_ISA_MIGRATION_RECEIPT_SCHEMA_V1);
    assert_eq!(receipt_to_arm.source_arch, NodeArch::X86_64Linux);
    assert_eq!(receipt_to_arm.target_arch, NodeArch::Aarch64Linux);
    assert!(receipt_to_arm.is_cross_isa);
    assert_eq!(receipt_to_arm.previous_epoch, 1);
    assert_eq!(receipt_to_arm.new_epoch, 2);
    assert_eq!(receipt_to_arm.preserved_idempotency_keys, 2);
    assert!(receipt_to_arm.freeze_latency_micros > 0);
    assert!(receipt_to_arm.receipt_digest.starts_with("blake3:"));

    verify_arm_dedup_and_return_transfer(&mut router, &mut handler, &module_ref);
}

#[test]
fn cross_isa_portable_transfer_rejects_tampering_module_mismatch_stale_and_quarantined() {
    let mut router = ClusterActorRouter::new(10).unwrap();
    router.register_node_with_arch("aspen1", NodeArch::X86_64Linux);
    router.register_node_with_arch("britton-mac-pro", NodeArch::Aarch64Linux);

    let module_ref = super::super::digest::blake3_ref(b"module-alpha");
    let wrong_module_ref = super::super::digest::blake3_ref(b"module-beta");
    router.place_actor("actor-sec", "aspen1", 0u64.to_le_bytes().to_vec(), 0).unwrap();
    router.pin_actor_module("actor-sec", &module_ref).unwrap();

    let mut handler = super::AccumulatorHandler::default();
    let p1 = 1u64.to_le_bytes();
    router
        .execute_on_node(&super::exec_req("actor-sec", "aspen1", 1, "c1", &p1, 1), &mut handler)
        .unwrap();

    // 1. Tampered linear memory fails closed.
    let mut bad_mem = make_portable_snapshot("actor-sec", NodeArch::X86_64Linux, &module_ref, 1, &["c1"], 1);
    bad_mem.linear_memory[0] ^= 0xAA;
    assert!(matches!(
        router.migrate_actor_portable("actor-sec", "aspen1", "britton-mac-pro", bad_mem, 2),
        Err(ClusterRouterError::PortableSnapshotInvalid { .. })
    ));

    // 2. Mismatched module_blake3 fails closed.
    let bad_mod = make_portable_snapshot("actor-sec", NodeArch::X86_64Linux, &wrong_module_ref, 1, &["c1"], 1);
    assert!(matches!(
        router.migrate_actor_portable("actor-sec", "aspen1", "britton-mac-pro", bad_mod, 2),
        Err(ClusterRouterError::ModuleDigestMismatch { .. })
    ));

    // 3. Spoofed source_arch fails closed.
    let bad_arch = make_portable_snapshot("actor-sec", NodeArch::Aarch64Linux, &module_ref, 1, &["c1"], 1);
    assert!(matches!(
        router.migrate_actor_portable("actor-sec", "aspen1", "britton-mac-pro", bad_arch, 2),
        Err(ClusterRouterError::PortableSnapshotInvalid { .. })
    ));

    // 4. Stale snapshot sequence rollback fails closed.
    let stale_seq = make_portable_snapshot("actor-sec", NodeArch::X86_64Linux, &module_ref, 0, &[], 0);
    assert!(matches!(
        router.migrate_actor_portable("actor-sec", "aspen1", "britton-mac-pro", stale_seq, 2),
        Err(ClusterRouterError::StaleSnapshotSequence {
            snapshot_seq: 0,
            committed_seq: 1,
            ..
        })
    ));

    // 5. Expired source lease cannot live-migrate fail-closed.
    let valid_snap = make_portable_snapshot("actor-sec", NodeArch::X86_64Linux, &module_ref, 1, &["c1"], 1);
    assert!(matches!(
        router.migrate_actor_portable("actor-sec", "aspen1", "britton-mac-pro", valid_snap.clone(), 10),
        Err(ClusterRouterError::LeaseExpired { .. })
    ));

    // 6. Quarantined actor cannot migrate fail-closed.
    let mut trap_h = super::AccumulatorHandler {
        inject_trap_on: Some("boom".into()),
        ..Default::default()
    };
    assert!(matches!(
        router.execute_on_node(&super::exec_req("actor-sec", "aspen1", 1, "boom", &p1, 2), &mut trap_h),
        Err(ClusterRouterError::Quarantined(_))
    ));
    assert!(matches!(
        router.migrate_actor_portable("actor-sec", "aspen1", "britton-mac-pro", valid_snap, 3),
        Err(ClusterRouterError::ActorQuarantined { .. })
    ));

    // 7. N3: Uppercase hex / non-hex blake3 module pin fails closed.
    router.place_actor("actor-hex", "aspen1", 0u64.to_le_bytes().to_vec(), 0).unwrap();
    assert!(matches!(
        router.pin_actor_module("actor-hex", format!("blake3:{}", "A".repeat(64))),
        Err(ClusterRouterError::PortableSnapshotInvalid { .. })
    ));
    assert!(matches!(
        router.pin_actor_module("actor-hex", format!("blake3:{}", "z".repeat(64))),
        Err(ClusterRouterError::PortableSnapshotInvalid { .. })
    ));
}

#[test]
fn b4_migrate_actor_portable_followed_by_failover_succeeds_without_false_replay_divergence() {
    let mut router = ClusterActorRouter::new(10).unwrap();
    router.register_node_with_arch("aspen1", NodeArch::X86_64Linux);
    router.register_node_with_arch("britton-mac-pro", NodeArch::Aarch64Linux);
    router.register_node_with_arch("aspen2", NodeArch::X86_64Linux);

    let module_ref = super::super::digest::blake3_ref(b"module-b4");
    router.place_actor("actor-b4", "aspen1", 10u64.to_le_bytes().to_vec(), 0).unwrap();
    router.pin_actor_module("actor-b4", &module_ref).unwrap();

    let mut handler = super::AccumulatorHandler::default();
    let p5 = 5u64.to_le_bytes();
    router
        .execute_on_node(&super::exec_req("actor-b4", "aspen1", 1, "cmd-1", &p5, 1), &mut handler)
        .unwrap();

    // Cross-ISA live migrate aspen1 (x86_64-linux) -> britton-mac-pro (aarch64-linux).
    let snap = make_portable_snapshot("actor-b4", NodeArch::X86_64Linux, &module_ref, 1, &["cmd-1"], 15);
    let migration = router.migrate_actor_portable("actor-b4", "aspen1", "britton-mac-pro", snap, 2).unwrap();
    assert_eq!(migration.new_epoch, 2);

    // Immediately crash britton-mac-pro and fail over to aspen2 after lease expiry.
    // ActorSnapshot::state_ref MUST match ActorSnapshot::state_bytes (no false ReplayDivergence!).
    router.set_node_state("britton-mac-pro", ClusterNodeState::Crashed).unwrap();
    let mut replay_handler = super::AccumulatorHandler::default();
    let failover = router.failover_actor("actor-b4", "aspen2", 12, &mut replay_handler).unwrap();
    assert_eq!(failover.previous_owner, "britton-mac-pro");
    assert_eq!(failover.new_owner, "aspen2");
    assert_eq!(failover.new_epoch, 3);
    assert_eq!(failover.replayed_entries, 1);
    assert!(router.quarantines().is_empty());
    assert_eq!(router.snapshot("actor-b4").unwrap().state_bytes, 15u64.to_le_bytes());
}

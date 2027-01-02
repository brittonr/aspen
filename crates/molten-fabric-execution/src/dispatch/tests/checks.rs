//! Negative and failover-after-migration tests for cross-ISA portable actor transfers.

use super::super::*;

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
        .execute_on_node(
            &ActorInvocationRequest {
                actor_id: "actor-sec",
                node_id: "aspen1",
                presented_epoch: 1,
                command_id: "c1",
                payload: &p1,
                now_tick: 1,
            },
            &mut handler,
        )
        .unwrap();

    let mut bad_mem = super::migration::make_portable_snapshot(super::migration::SnapshotFixture {
        actor_id: "actor-sec",
        arch: NodeArch::X86_64Linux,
        module_blake3: &module_ref,
        committed_seq: 1,
        keys: &["c1"],
        counter: 1,
    });
    bad_mem.linear_memory[0] ^= 0xAA;
    assert!(matches!(
        router.migrate_actor_portable(PortableSnapshotTransfer {
            actor_id: "actor-sec",
            source_node: "aspen1",
            target_node: "britton-mac-pro",
            snapshot: bad_mem,
            now_tick: 2
        }),
        Err(ClusterRouterError::PortableSnapshotInvalid { .. })
    ));

    let bad_mod = super::migration::make_portable_snapshot(super::migration::SnapshotFixture {
        actor_id: "actor-sec",
        arch: NodeArch::X86_64Linux,
        module_blake3: &wrong_module_ref,
        committed_seq: 1,
        keys: &["c1"],
        counter: 1,
    });
    assert!(matches!(
        router.migrate_actor_portable(PortableSnapshotTransfer {
            actor_id: "actor-sec",
            source_node: "aspen1",
            target_node: "britton-mac-pro",
            snapshot: bad_mod,
            now_tick: 2
        }),
        Err(ClusterRouterError::ModuleDigestMismatch { .. })
    ));

    let bad_arch = super::migration::make_portable_snapshot(super::migration::SnapshotFixture {
        actor_id: "actor-sec",
        arch: NodeArch::Aarch64Linux,
        module_blake3: &module_ref,
        committed_seq: 1,
        keys: &["c1"],
        counter: 1,
    });
    assert!(matches!(
        router.migrate_actor_portable(PortableSnapshotTransfer {
            actor_id: "actor-sec",
            source_node: "aspen1",
            target_node: "britton-mac-pro",
            snapshot: bad_arch,
            now_tick: 2
        }),
        Err(ClusterRouterError::PortableSnapshotInvalid { .. })
    ));

    let stale_seq = super::migration::make_portable_snapshot(super::migration::SnapshotFixture {
        actor_id: "actor-sec",
        arch: NodeArch::X86_64Linux,
        module_blake3: &module_ref,
        committed_seq: 0,
        keys: &[],
        counter: 0,
    });
    assert!(matches!(
        router.migrate_actor_portable(PortableSnapshotTransfer {
            actor_id: "actor-sec",
            source_node: "aspen1",
            target_node: "britton-mac-pro",
            snapshot: stale_seq,
            now_tick: 2
        }),
        Err(ClusterRouterError::StaleSnapshotSequence {
            snapshot_seq: 0,
            committed_seq: 1,
            ..
        })
    ));

    let valid_snap = super::migration::make_portable_snapshot(super::migration::SnapshotFixture {
        actor_id: "actor-sec",
        arch: NodeArch::X86_64Linux,
        module_blake3: &module_ref,
        committed_seq: 1,
        keys: &["c1"],
        counter: 1,
    });
    assert!(matches!(
        router.migrate_actor_portable(PortableSnapshotTransfer {
            actor_id: "actor-sec",
            source_node: "aspen1",
            target_node: "britton-mac-pro",
            snapshot: valid_snap.clone(),
            now_tick: 10
        }),
        Err(ClusterRouterError::LeaseExpired { .. })
    ));

    let mut trap_h = super::AccumulatorHandler {
        inject_trap_on: Some("boom".into()),
        ..Default::default()
    };
    assert!(matches!(
        router.execute_on_node(
            &ActorInvocationRequest {
                actor_id: "actor-sec",
                node_id: "aspen1",
                presented_epoch: 1,
                command_id: "boom",
                payload: &p1,
                now_tick: 2
            },
            &mut trap_h,
        ),
        Err(ClusterRouterError::Quarantined(_))
    ));
    assert!(matches!(
        router.migrate_actor_portable(PortableSnapshotTransfer {
            actor_id: "actor-sec",
            source_node: "aspen1",
            target_node: "britton-mac-pro",
            snapshot: valid_snap,
            now_tick: 3
        }),
        Err(ClusterRouterError::ActorQuarantined { .. })
    ));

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
        .execute_on_node(
            &ActorInvocationRequest {
                actor_id: "actor-b4",
                node_id: "aspen1",
                presented_epoch: 1,
                command_id: "cmd-1",
                payload: &p5,
                now_tick: 1,
            },
            &mut handler,
        )
        .unwrap();

    let snap = super::migration::make_portable_snapshot(super::migration::SnapshotFixture {
        actor_id: "actor-b4",
        arch: NodeArch::X86_64Linux,
        module_blake3: &module_ref,
        committed_seq: 1,
        keys: &["cmd-1"],
        counter: 15,
    });
    let migration = router
        .migrate_actor_portable(PortableSnapshotTransfer {
            actor_id: "actor-b4",
            source_node: "aspen1",
            target_node: "britton-mac-pro",
            snapshot: snap,
            now_tick: 2,
        })
        .unwrap();
    assert_eq!(migration.new_epoch, 2);

    router.set_node_state("britton-mac-pro", ClusterNodeState::Crashed).unwrap();
    let mut replay_handler = super::AccumulatorHandler::default();
    let failover = router
        .failover_actor(
            ActorHandoverRequest {
                actor_id: "actor-b4",
                target_node: "aspen2",
                now_tick: 12,
            },
            &mut replay_handler,
        )
        .unwrap();
    assert_eq!(failover.previous_owner, "britton-mac-pro");
    assert_eq!(failover.new_owner, "aspen2");
    assert_eq!(failover.new_epoch, 3);
    assert_eq!(failover.replayed_entries, 1);
    assert!(router.quarantines().is_empty());
    assert_eq!(router.snapshot("actor-b4").unwrap().state_bytes, 15u64.to_le_bytes());
}

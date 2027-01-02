//! Portable snapshot and cross-ISA live migration tests.

use super::super::*;

pub(super) struct SnapshotFixture<'a> {
    pub(super) actor_id: &'a str,
    pub(super) arch: NodeArch,
    pub(super) module_blake3: &'a str,
    pub(super) committed_seq: u64,
    pub(super) keys: &'a [&'a str],
    pub(super) counter: u64,
}

pub(super) fn make_portable_snapshot(spec: SnapshotFixture<'_>) -> PortableActorSnapshotV1 {
    let SnapshotFixture {
        actor_id,
        arch,
        module_blake3,
        committed_seq,
        keys,
        counter,
    } = spec;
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
    let snap = PortableActorSnapshotV1::seal(ActorSnapshotSealInput {
        actor_id: actor_id.to_owned(),
        source_arch: arch,
        module_blake3: module_blake3.to_owned(),
        linear_memory_pages: 1,
        linear_memory: memory,
        globals_canonical: globals,
        committed_seq,
        idempotency_keys,
    })
    .unwrap();
    assert_eq!(snap.linear_memory_pages, 1);
    assert_eq!(snap.committed_seq, committed_seq);
    snap
}

fn verify_arm_dedup_and_return_transfer(
    router: &mut ClusterActorRouter,
    handler: &mut super::AccumulatorHandler,
    module_ref: &str,
) {
    let p2 = 2u64.to_le_bytes();
    let stale = router.execute_on_node(
        &ActorInvocationRequest {
            actor_id: "actor-wasm",
            node_id: "aspen1",
            presented_epoch: 1,
            command_id: "cmd-stale",
            payload: &p2,
            now_tick: 3,
        },
        handler,
    );
    assert!(matches!(
        stale,
        Err(ClusterRouterError::StalePlacementEpoch {
            presented_epoch: 1,
            current_epoch: 2,
            ..
        })
    ));

    let p5 = 5u64.to_le_bytes();
    let dup_x86 = router
        .execute_on_node(
            &ActorInvocationRequest {
                actor_id: "actor-wasm",
                node_id: "britton-mac-pro",
                presented_epoch: 2,
                command_id: "cmd-x86-1",
                payload: &p5,
                now_tick: 3,
            },
            handler,
        )
        .unwrap();
    assert!(dup_x86.deduplicated);
    let dup_internal = router
        .execute_on_node(
            &ActorInvocationRequest {
                actor_id: "actor-wasm",
                node_id: "britton-mac-pro",
                presented_epoch: 2,
                command_id: "cmd-wasm-internal",
                payload: &p5,
                now_tick: 3,
            },
            handler,
        )
        .unwrap();
    assert!(dup_internal.deduplicated);
    assert_eq!(handler.side_effects, vec!["cmd-x86-1"]);

    let p7 = 7u64.to_le_bytes();
    let r2 = router
        .execute_on_node(
            &ActorInvocationRequest {
                actor_id: "actor-wasm",
                node_id: "britton-mac-pro",
                presented_epoch: 2,
                command_id: "cmd-arm-2",
                payload: &p7,
                now_tick: 4,
            },
            handler,
        )
        .unwrap();
    assert_eq!(r2.seq, 2);
    assert_eq!(handler.side_effects, vec!["cmd-x86-1", "cmd-arm-2"]);

    verify_return_transfer_to_x86(router, handler, module_ref, &p7);
}

fn verify_return_transfer_to_x86(
    router: &mut ClusterActorRouter,
    handler: &mut super::AccumulatorHandler,
    module_ref: &str,
    p7: &[u8],
) {
    let snap_arm = make_portable_snapshot(SnapshotFixture {
        actor_id: "actor-wasm",
        arch: NodeArch::Aarch64Linux,
        module_blake3: module_ref,
        committed_seq: 2,
        keys: &["cmd-x86-1", "cmd-wasm-internal", "cmd-arm-2"],
        counter: 22,
    });
    let receipt_to_x86 = router
        .migrate_actor_portable(PortableSnapshotTransfer {
            actor_id: "actor-wasm",
            source_node: "britton-mac-pro",
            target_node: "aspen2",
            snapshot: snap_arm,
            now_tick: 5,
        })
        .unwrap();
    assert_eq!(receipt_to_x86.source_arch, NodeArch::Aarch64Linux);
    assert_eq!(receipt_to_x86.target_arch, NodeArch::X86_64Linux);
    assert_eq!(receipt_to_x86.new_epoch, 3);
    assert_eq!(router.migration_receipts().len(), 2);

    let dup_arm = router
        .execute_on_node(
            &ActorInvocationRequest {
                actor_id: "actor-wasm",
                node_id: "aspen2",
                presented_epoch: 3,
                command_id: "cmd-arm-2",
                payload: p7,
                now_tick: 6,
            },
            handler,
        )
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
        .execute_on_node(
            &ActorInvocationRequest {
                actor_id: "actor-wasm",
                node_id: "aspen1",
                presented_epoch: 1,
                command_id: "cmd-x86-1",
                payload: &p5,
                now_tick: 1,
            },
            &mut handler,
        )
        .unwrap();
    assert_eq!(r1.seq, 1);
    assert_eq!(handler.side_effects, vec!["cmd-x86-1"]);

    let snap_x86 = make_portable_snapshot(SnapshotFixture {
        actor_id: "actor-wasm",
        arch: NodeArch::X86_64Linux,
        module_blake3: &module_ref,
        committed_seq: 1,
        keys: &["cmd-x86-1", "cmd-wasm-internal"],
        counter: 15,
    });
    let receipt_to_arm = router
        .migrate_actor_portable(PortableSnapshotTransfer {
            actor_id: "actor-wasm",
            source_node: "aspen1",
            target_node: "britton-mac-pro",
            snapshot: snap_x86,
            now_tick: 2,
        })
        .unwrap();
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

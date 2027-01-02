use super::super::*;

// Log mutations larger than one durable operation: a follower's catch-up batch is bounded by entry
// count, so the port writes it as pages within the namespace's operation bound.

pub(in super::super) fn paged_adapter(root: &std::path::Path) -> crate::fabric_durability::RedbDurableStateAdapter {
    // The shared adapter-test profile: 1 KiB operations, the bound the live cluster and the
    // ChaosControl guest node run under.
    crate::fabric_durability::RedbDurableStateAdapter::open(
        root,
        crate::fabric_durability::tests::profile(crate::fabric_durability::DurableAdapterKind::LiveRedb),
        crate::fabric_durability::tests::descriptor(),
    )
    .expect("Redb adapter")
}

// r[verify molten.fabric_consistency.live_service_ports]
#[test]
pub(in super::super) fn redb_replica_port_pages_a_catch_up_batch_over_one_durable_operation_and_recovers_it() {
    let root = crate::test_support::process_workspace("live-raft-redb-paged-catch-up").expect("workspace");
    let group = super::super::tests::active_group();
    let initial = super::super::tests::started_state(&group, super::super::tests::NODE_A);
    let log_ref = super::super::tests::test_ref("paged-durable-log");
    let store_ref = super::super::tests::test_ref("paged-snapshot-store");
    let refs = ReplicaStorageRefs {
        durable_log_ref: log_ref,
        snapshot_store_ref: store_ref,
    };
    let mut port = RedbReplicaPort::new(paged_adapter(&root), refs.clone()).expect("Redb replica port");
    port.persist_hard_state(TERM, None, HardStateRecovery::NotRequired).expect("hard state");
    let first = entry(ENTRY_INDEX, "paged-first");
    port.persist_entries(None, &[first.clone(), entry(SECOND_ENTRY_INDEX, "paged-stale")])
        .expect("one page");
    port.flush_log(SECOND_ENTRY_INDEX).expect("flush");
    // A leader's catch-up replaces index 2 onward with more entries than one 1 KiB operation holds.
    let catch_up = (SECOND_ENTRY_INDEX..=7).map(|index| entry(index, &format!("paged-{index}"))).collect::<Vec<_>>();
    port.persist_entries(Some(SECOND_ENTRY_INDEX), &catch_up).expect("paged catch-up");
    let maximum = port.adapter().profile().profile.max_operation_bytes;
    let pages = &port.adapter().state().buffered_log;
    assert!(pages.len() > 1, "the catch-up needs more than one operation");
    assert!(pages.iter().all(|page| u64::try_from(page.value.len()).is_ok_and(|bytes| bytes <= maximum)));
    port.flush_log(7).expect("paged flush");
    drop(port);

    let reopened = RedbReplicaPort::new(paged_adapter(&root), refs).expect("reopened replica port");
    let recovery = reopened.plan_recovery(recovery_start_plan(&group, initial)).expect("paged recovery");
    let expected = std::iter::once(first).chain(catch_up).collect::<Vec<_>>();
    assert_eq!(recovery.start_plan.state.log, expected, "pages replay as the one truncating mutation");
}

// r[verify molten.fabric_consistency.live_service_ports]
#[test]
pub(in super::super) fn redb_replica_port_denies_paged_entries_over_the_namespace_bounds_without_mutation() {
    let root = crate::test_support::process_workspace("live-raft-redb-over-bound").expect("workspace");
    let mut port = RedbReplicaPort::new(paged_adapter(&root), ReplicaStorageRefs {
        durable_log_ref: super::super::tests::test_ref("Redb-negative-durable-log"),
        snapshot_store_ref: super::super::tests::test_ref("Redb-negative-snapshot-store"),
    })
    .expect("Redb replica durability port");
    let entries = (1..=u64::try_from(MAX_REPLICA_MESSAGE_ENTRIES).expect("bounded batch"))
        .map(|index| entry(index, &format!("over-bound-entry-{index}")))
        .collect::<Vec<_>>();
    // A full message batch pages into more records and bytes than the 32-record, 16 KiB namespace
    // admits: the first pages fit, so the denial must come before any of them is buffered.
    let error = port.persist_entries(None, &entries).expect_err("over-bound durability operation must deny");
    assert!(error.to_string().contains("durable adapter append denied"), "unexpected error: {error}");
    assert!(port.adapter().state().buffered_log.is_empty());
    assert!(port.adapter().state().durable_log.is_empty());
}

// r[verify molten.fabric_consistency.live_service_ports]
#[test]
pub(in super::super) fn a_full_message_batch_is_one_durable_operation_under_the_reliability_service_bound() {
    let root = crate::test_support::process_workspace("live-raft-redb-service-batch").expect("workspace");
    let mut port = open_large_suffix_port(&root);
    let entries = (1..=u64::try_from(MAX_REPLICA_MESSAGE_ENTRIES).expect("bounded batch"))
        .map(|index| entry(index, &format!("service-batch-{index}")))
        .collect::<Vec<_>>();
    port.persist_entries(None, &entries).expect("full batch");
    assert_eq!(port.adapter().state().buffered_log.len(), 1, "64 KiB holds a full batch without paging");
}

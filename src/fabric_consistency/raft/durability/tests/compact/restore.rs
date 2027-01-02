use super::super::*;

// The empty start, and the durable rebuild marker it sets. Included by `durability/tests.rs`.

pub(in super::super) fn open_plain_port(root: &std::path::Path) -> RedbReplicaPort {
    let adapter = crate::fabric_durability::RedbDurableStateAdapter::open(
        root,
        crate::fabric_durability::tests::profile(crate::fabric_durability::DurableAdapterKind::LiveRedb),
        crate::fabric_durability::tests::descriptor(),
    )
    .expect("Redb adapter");
    RedbReplicaPort::new(adapter, ReplicaStorageRefs {
        durable_log_ref: super::super::tests::test_ref("rebuild-log"),
        snapshot_store_ref: super::super::tests::test_ref("rebuild-snapshots"),
    })
    .expect("port")
}

pub(in super::super) fn start_plan() -> ReplicaStartPlan {
    let group = super::super::tests::active_group();
    recovery_start_plan(&group, super::super::tests::started_state(&group, super::super::tests::NODE_A))
}

pub(in super::super) fn recovered_rejoin(port: &RedbReplicaPort) -> ReplicaRejoin {
    port.plan_recovery(start_plan()).expect("recovery").start_plan.state.rejoin
}

pub(in super::super) fn rebuild_round(rejoin: &ReplicaRejoin, cause: RebuildCause) -> String {
    match rejoin {
        ReplicaRejoin::Rebuilding(rebuild) if rebuild.cause == cause && rebuild.fence_term().is_none() => {
            rebuild.round_ref.clone()
        }
        other => panic!("expected a {cause:?} rebuild in its floor phase, got {other:?}"),
    }
}

/// The start `port` plans for [`start_plan`].
pub(in super::super) fn planned(port: &mut RedbReplicaPort) -> PlannedStart {
    port.plan_start(start_plan()).expect("a live start plans")
}

/// Plan a start over the empty `port`: one durable record, the set marker (recovery reads it back
/// as the rebuild), precedes every effect of the start, and those effects are unchanged.
pub(in super::super) fn start_empty(port: &mut RedbReplicaPort) -> ReplicaStartPlan {
    let PlannedStart::Empty(plan) = planned(port) else {
        panic!("an empty namespace takes the empty start");
    };
    assert_eq!(plan.initial_effects, start_plan().initial_effects, "the marker is no start effect");
    assert_eq!(port.adapter().state().durable_log.len(), 1, "only the marker is durable before the start");
    *plan
}

// r[verify molten.consensus.disk_loss_rebuild_entry]
#[test]
pub(in super::super) fn an_empty_start_rebuilds_and_every_restart_resumes_it_until_admission() {
    let root = crate::test_support::process_workspace("live-raft-empty-start").expect("workspace");
    let mut port = open_plain_port(&root);
    let plan = start_empty(&mut port);
    let started = rebuild_round(&plan.state.rejoin, RebuildCause::EmptyStart);
    assert_eq!(plan.state.current_term, INITIAL_TERM, "an empty start keeps the initial term");
    let PlannedStart::Recovered(again) = planned(&mut port) else {
        panic!("a marked namespace is no longer empty");
    };
    rebuild_round(&again.start_plan.state.rejoin, RebuildCause::EmptyStart);
    drop(port);
    let first = rebuild_round(&recovered_rejoin(&open_plain_port(&root)), RebuildCause::EmptyStart);
    let second = rebuild_round(&recovered_rejoin(&open_plain_port(&root)), RebuildCause::EmptyStart);
    assert_ne!(started, first, "every start draws a fresh round ref");
    assert_ne!(first, second, "every restart draws a fresh round ref");

    let mut port = open_plain_port(&root);
    port.persist_hard_state(TERM, None, HardStateRecovery::Required)
        .expect("an intent fence inside the rebuild");
    drop(port);
    rebuild_round(&recovered_rejoin(&open_plain_port(&root)), RebuildCause::EmptyStart);
    let mut port = open_plain_port(&root);
    port.persist_rebuild_marker(None).expect("admission clears the marker");
    port.persist_hard_state(TERM, None, HardStateRecovery::NotRequired).expect("the cleared fence");
    drop(port);
    assert_eq!(recovered_rejoin(&open_plain_port(&root)), ReplicaRejoin::Voter);
}

// r[verify molten.consensus.disk_loss_rebuild_entry]
#[test]
pub(in super::super) fn a_namespace_holding_state_never_takes_the_empty_start() {
    let root = crate::test_support::process_workspace("live-raft-empty-start-refused").expect("workspace");
    let mut port = open_plain_port(&root);
    port.persist_hard_state(TERM, Some(super::super::tests::NODE_A), HardStateRecovery::NotRequired)
        .expect("a durable vote");
    let PlannedStart::Recovered(recovered) = planned(&mut port) else {
        panic!("held state is never rebuilt over");
    };
    assert_eq!(recovered.start_plan.state.rejoin, ReplicaRejoin::Voter, "the start recovers a voter");
    drop(port);
    assert_eq!(recovered_rejoin(&open_plain_port(&root)), ReplicaRejoin::Voter, "a healthy store stays a voter");
}

/// Compact a store that began with a `Detected` rebuild marker; the retained state carries
/// `rebuild` as a rebuilding member's planned state would. The snapshot runs as the executor runs
/// a guarded batch: the intent fence, the compacting snapshot (whose base replays as
/// recovery-required), then the cleared intent.
pub(in super::super) fn compacted_rejoin(label: &str, rebuild: Option<RebuildCause>) -> ReplicaRejoin {
    let root = crate::test_support::process_workspace(label).expect("workspace");
    let mut port = open_compacting_port(&root);
    port.persist_rebuild_marker(Some(RebuildCause::Detected)).expect("set marker");
    let mut durable = DurableLeader::elected(port);
    let mut pending = None;
    let mut write = 0;
    while pending.is_none() {
        pending = durable.commit(&format!("{label}-{write}"));
        write += 1;
    }
    let event = pending.expect("a due snapshot");
    let transition = apply_replica_event(&durable.leader, event).expect("snapshot transition");
    let ReplicaEffect::PersistSnapshot {
        snapshot,
        is_suffix_retained,
    } = &transition.effects[0]
    else {
        unreachable!("a snapshot transition persists its snapshot first");
    };
    let retained = ReplicaRetainedState {
        rebuild,
        ..ReplicaRetainedState::after(&transition.next, snapshot)
    };
    let (term, voted_for) = (transition.next.current_term, transition.next.voted_for.as_deref());
    durable
        .port
        .persist_hard_state(term, voted_for, HardStateRecovery::Required)
        .expect("the executor's intent fence");
    durable
        .port
        .persist_snapshot(snapshot, SuffixRetention::from(*is_suffix_retained), &retained)
        .expect("compacting snapshot");
    durable
        .port
        .persist_hard_state(term, voted_for, HardStateRecovery::NotRequired)
        .expect("the executor's cleared intent");
    assert!(durable.port.adapter().state().durable_log.first().is_some_and(|record| record.sequence > 0));
    debug_assert!(write >= 1);
    let DurableLeader { port, .. } = durable;
    drop(port);
    recovered_state(&open_compacting_port(&root)).rejoin
}

// r[verify molten.consensus.disk_loss_rebuild_entry]
#[test]
pub(in super::super) fn a_rebuild_marker_outlives_the_compaction_that_truncates_it() {
    rebuild_round(
        &compacted_rejoin("live-raft-rebuild-compacted", Some(RebuildCause::Detected)),
        RebuildCause::Detected,
    );
    // Without the rewrite after the base, truncation drops the marker and the member restarts as a
    // voter.
    assert_eq!(compacted_rejoin("live-raft-rebuild-compacted-unmarked", None), ReplicaRejoin::Voter);
}

/// A crash right after an empty start made its marker durable leaves a namespace with Raft records
/// and no committed history, so a store a service derives from committed entries may still start
/// from its genesis; a durable commit is committed history.
// r[verify molten.consensus.disk_loss_rebuild_entry]
#[test]
pub(in super::super) fn a_marker_only_namespace_recovers_no_committed_history() {
    let root = crate::test_support::process_workspace("live-raft-marker-only").expect("workspace");
    let mut port = open_plain_port(&root);
    assert!(!planned(&mut port).has_committed_history(), "an empty start has none");
    drop(port);
    let mut port = open_plain_port(&root);
    assert!(!port.adapter().state().durable_log.is_empty(), "the marker is a durable Raft record");
    let marked = planned(&mut port);
    assert!(matches!(marked, PlannedStart::Recovered(_)), "the marked namespace recovers");
    assert!(!marked.has_committed_history(), "the marker alone is no committed history");
    port.persist_hard_state(TERM, None, HardStateRecovery::NotRequired).expect("a durable term");
    port.persist_entries(None, &[entry(ENTRY_INDEX, "uncommitted")]).expect("an entry");
    port.flush_log(ENTRY_INDEX).expect("flushed");
    assert!(!planned(&mut port).has_committed_history(), "nor are hard state and uncommitted entries");
    port.persist_rebuild_marker(None).expect("admitted");
    port.persist_commit(ENTRY_INDEX).expect("a durable commit");
    drop(port);
    assert!(planned(&mut open_plain_port(&root)).has_committed_history(), "a durable commit is history");
}

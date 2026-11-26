//! Snapshots and recovery: restore equivalence, tampered snapshots, group mismatches, log gaps.

use crate::registry::ControlRegistryReadInput;
use crate::registry::ControlRegistryRuntime;
use crate::registry::RaftRecoveryInput;
use crate::registry::RaftSnapshot;
use crate::registry::RaftSnapshotInput;
use crate::registry::parse_raft_snapshot;
use crate::registry::read_control_registry;
use crate::registry::recover_control_registry;
use crate::registry::snapshot_control_registry;

const SNAPSHOT_RECORD_FIELD_COUNT: u64 = 10;
const SNAPSHOT_CONTENT_REF_FIELD_INDEX: usize = 5;
const SNAPSHOT_STATE_FIELD_INDEX: usize = 6;

fn snapshot_of(runtime: &ControlRegistryRuntime) -> RaftSnapshot {
    snapshot_control_registry(&RaftSnapshotInput {
        group_ref: runtime.manifest.manifest_ref.clone(),
        term: runtime.term,
        index: runtime.committed_index,
        state: runtime.state.value.clone(),
        log_refs: runtime.log_entries.iter().map(|entry| entry.entry_ref.clone()).collect(),
    })
    .expect("snapshot")
}

fn recover(
    group_ref: String,
    snapshot: &RaftSnapshot,
    log_entries: Vec<molten_preserves_core::model::PackedValue>,
) -> crate::registry::RaftRecoveryReceipt {
    recover_control_registry(&RaftRecoveryInput {
        group_ref,
        snapshot: snapshot.value.clone(),
        log_entries,
    })
    .expect("recover")
}

fn replace_snapshot_field(
    snapshot: &molten_preserves_core::model::PackedValue,
    field_index: usize,
    replacement: molten_preserves_core::model::PackedValue,
) -> molten_preserves_core::model::PackedValue {
    let labels = ("raft-snapshot-v1", "raft-snapshot-v1");
    super::support::relabel(snapshot, labels, SNAPSHOT_RECORD_FIELD_COUNT, &[(field_index, replacement)])
}

#[test]
fn local_cluster_applies_reads_snapshots_and_recovers() {
    let runtime = super::support::fixture_runtime();
    assert_eq!(runtime.committed_index, 3);
    assert_eq!(runtime.state.entries.len(), 3);
    let read = read_control_registry(&ControlRegistryReadInput {
        runtime: &runtime,
        read_consistency_mode: crate::vocab::READ_CONSISTENCY_LOCAL_COMMITTED.to_owned(),
        namespace: "protocol".to_owned(),
        name: "proto:request-response".to_owned(),
        authority_refs: super::support::auth(),
        resource_refs: super::support::resources(),
    })
    .expect("read registry");
    assert_eq!(read.decision, "pass");
    assert!(read.target_ref.is_some());
    let snapshot = snapshot_of(&runtime);
    let recovery = recover(runtime.manifest.manifest_ref.clone(), &snapshot, Vec::new());
    assert_eq!(recovery.decision, "pass");
    assert_eq!(recovery.restored_state_ref.as_deref(), Some(runtime.state.state_ref.as_str()));
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn raft_control_registry_snapshot_restore_equivalence_and_negative_evidence() {
    // r[verify molten.consensus_state_machine_proof.snapshot_restore_equivalence]
    let runtime = super::support::fixture_runtime();
    let snapshot = snapshot_of(&runtime);
    let recovery = recover(runtime.manifest.manifest_ref.clone(), &snapshot, Vec::new());
    assert_eq!(recovery.decision, super::support::RAFT_DECISION_PASS);
    assert_eq!(snapshot.state.state_ref, runtime.state.state_ref);
    assert_eq!(recovery.restored_state_ref.as_deref(), Some(snapshot.state.state_ref.as_str()));
    molten_preserves_core::identity::validate_ref(&snapshot.snapshot_ref).expect("snapshot ref");
    molten_preserves_core::identity::validate_ref(&recovery.receipt_ref).expect("recovery receipt ref");

    let tampered_content =
        molten_preserves_core::build::record("content-ref", vec![molten_preserves_core::build::string(
            super::support::test_ref("tampered-content"),
        )]);
    let tampered_snapshot = replace_snapshot_field(&snapshot.value, SNAPSHOT_CONTENT_REF_FIELD_INDEX, tampered_content);
    let tampered = parse_raft_snapshot(&tampered_snapshot).expect_err("tampered snapshot denial");
    assert_eq!(tampered.to_string(), "raft snapshot state/content ref mismatch");

    let missing_state =
        molten_preserves_core::build::record("state", vec![molten_preserves_core::build::record("none", Vec::new())]);
    let missing_state_snapshot = replace_snapshot_field(&snapshot.value, SNAPSHOT_STATE_FIELD_INDEX, missing_state);
    let error = parse_raft_snapshot(&missing_state_snapshot).expect_err("missing state");
    assert_eq!(error.to_string(), "expected <control-registry-state-v1 ...>");

    let mismatched_group = recover(super::support::test_ref("wrong-recovery-group"), &snapshot, Vec::new());
    assert_eq!(mismatched_group.decision, super::support::RAFT_DECISION_DENY);
    assert!(mismatched_group.restored_state_ref.is_none());
    let diagnostics = mismatched_group.diagnostics.join(";");
    assert!(diagnostics.contains("snapshot group does not match recovery group"));
}

#[test]
fn recovery_denies_a_log_suffix_with_a_gap() {
    let runtime = super::support::fixture_runtime();
    let snapshot = snapshot_of(&runtime);
    let contiguous = runtime.log_entries.iter().map(|entry| entry.value.clone()).collect::<Vec<_>>();
    let replayed = recover(runtime.manifest.manifest_ref.clone(), &snapshot, contiguous);
    assert_eq!(replayed.decision, super::support::RAFT_DECISION_DENY, "the fixture log precedes the snapshot index");

    let gap_index = molten_preserves_core::build::record("index", vec![molten_preserves_core::build::u64_value(
        snapshot.index + 2,
    )]);
    let labels = ("raft-log-entry-v1", "raft-log-entry-v1");
    let gap_value = super::support::relabel(&runtime.log_entries[0].value, labels, 9, &[(3, gap_index)]);
    let recovery = recover(runtime.manifest.manifest_ref.clone(), &snapshot, vec![gap_value]);
    assert_eq!(recovery.decision, super::support::RAFT_DECISION_DENY);
    assert_eq!(recovery.diagnostics, vec![format!(
        "log gap at index {}; expected {}",
        snapshot.index + 2,
        snapshot.index + 1
    )]);

    let next_index = molten_preserves_core::build::record("index", vec![molten_preserves_core::build::u64_value(
        snapshot.index + 1,
    )]);
    let next_value = super::support::relabel(&runtime.log_entries[0].value, labels, 9, &[(3, next_index)]);
    let recovery = recover(runtime.manifest.manifest_ref.clone(), &snapshot, vec![next_value]);
    assert_eq!(recovery.decision, super::support::RAFT_DECISION_PASS);
}

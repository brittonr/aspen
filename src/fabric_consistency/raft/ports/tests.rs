use super::*;

const FIRST_INDEX: u64 = 1;
const SECOND_INDEX: u64 = 2;
const SERVICE_GENERATION: u64 = 1;
const CONTROL_TEST_CAPACITY: usize = 2;

#[derive(Debug, Default)]
struct RecordingBatchHandler {
    calls: usize,
    fail: bool,
    batches: Vec<CommittedBatch>,
}

impl CommittedBatchHandler for RecordingBatchHandler {
    fn restore_snapshot(&mut self, _snapshot: &SnapshotRestore) -> crate::failures::Result<String> {
        self.calls += 1;
        if self.fail {
            return Err(crate::failures::Failure::invalid_harness("injected application failure"));
        }
        Ok(super::tests::test_ref("application-snapshot-handler-evidence"))
    }

    fn apply_batch(&mut self, batch: &CommittedBatch) -> crate::failures::Result<String> {
        self.calls += 1;
        if self.fail {
            return Err(crate::failures::Failure::invalid_harness("injected application failure"));
        }
        self.batches.push(batch.clone());
        Ok(super::tests::test_ref("application-handler-evidence"))
    }
}

// r[verify molten.fabric_consistency.live_service_ports]
#[test]
fn application_applies_one_contiguous_admitted_batch() {
    let schema_ref = super::tests::test_ref("application-command-schema");
    let handler = RecordingBatchHandler::default();
    let mut port = application(schema_ref.clone(), handler).expect("application port");
    let entries = vec![entry(FIRST_INDEX, &schema_ref), entry(SECOND_INDEX, &schema_ref)];

    let receipt_ref = port.apply_committed(&entries).expect("committed batch");
    assert!(receipt_ref.starts_with("blake3:"));
    assert_eq!(port.last_applied_index(), SECOND_INDEX);
    assert_eq!(port.handler().calls, 1);
}

// r[verify molten.consensus.raft_replication_and_recovery_liveness]
#[test]
fn application_hands_every_batch_its_last_index_and_never_a_noop_as_a_command() {
    let schema_ref = super::tests::test_ref("application-noop-schema");
    let mut port = application(schema_ref.clone(), RecordingBatchHandler::default()).expect("application port");
    port.apply_committed(&[ReplicatedEntry::leader_noop(molten_raft_core::model::LogPosition {
        index: FIRST_INDEX,
        term: SERVICE_GENERATION,
    })])
    .expect("no-op batch");
    let command = entry(SECOND_INDEX + 1, &schema_ref);
    let noop = ReplicatedEntry::leader_noop(molten_raft_core::model::LogPosition {
        index: SECOND_INDEX,
        term: SERVICE_GENERATION + 1,
    });
    port.apply_committed(&[noop, command.clone()]).expect("failover batch");

    assert_eq!(port.last_applied_index(), SECOND_INDEX + 1);
    assert_eq!(port.handler().batches, vec![
        CommittedBatch {
            last_index: FIRST_INDEX,
            commands: Vec::new(),
        },
        CommittedBatch {
            last_index: SECOND_INDEX + 1,
            commands: vec![CommittedCommand {
                log_index: command.index,
                command: Command {
                    request_ref: command.request_ref,
                    command_ref: command.command_ref,
                    command_schema_ref: command.command_schema_ref,
                },
            }],
        },
    ]);
}

// r[verify molten.fabric_consistency.live_service_ports]
#[test]
fn application_receipt_of_a_batch_without_a_noop_keeps_its_exact_bytes() {
    let schema_ref = super::tests::test_ref("application-receipt-schema");
    let mut port = application(schema_ref.clone(), RecordingBatchHandler::default()).expect("application port");
    let entries = [entry(FIRST_INDEX, &schema_ref), entry(SECOND_INDEX, &schema_ref)];
    let receipt_ref = port.apply_committed(&entries).expect("committed batch");

    let entry_values = entries
        .iter()
        .map(|entry| {
            crate::codec::record("entry", vec![
                crate::codec::u64_value(entry.index),
                crate::codec::string(&entry.request_ref),
                crate::codec::string(&entry.command_ref),
                crate::codec::string(&entry.command_schema_ref),
            ])
        })
        .collect();
    let expected = crate::codec::record("raft-application-batch-v1", vec![
        crate::codec::string(super::tests::test_ref("application-manifest")),
        crate::codec::string(super::tests::test_ref("application-handler")),
        crate::codec::u64_value(FIRST_INDEX),
        crate::codec::u64_value(SECOND_INDEX),
        crate::codec::sequence(entry_values),
        crate::codec::string(super::tests::test_ref("application-handler-evidence")),
    ]);
    assert_eq!(receipt_ref, crate::codec::canonical_hash(&expected).expect("expected receipt"));
}

// r[verify molten.fabric_consistency.live_service_ports]
#[test]
fn application_restores_bound_snapshot_once() {
    let schema_ref = super::tests::test_ref("snapshot-command-schema");
    let handler = RecordingBatchHandler::default();
    let mut port = application(schema_ref, handler).expect("application port");
    let mut snapshot = ReplicaSnapshot {
        snapshot_ref: String::new(),
        group_binding_ref: super::tests::test_ref("application-group"),
        membership_ref: super::tests::test_ref("application-snapshot-membership"),
        config_epoch: SERVICE_GENERATION,
        fencing_epoch: SERVICE_GENERATION,
        last_included_index: FIRST_INDEX,
        last_included_term: SERVICE_GENERATION,
        application_state_ref: super::tests::test_ref("application-snapshot-state"),
        completed_requests: std::collections::BTreeMap::from([(
            super::tests::test_ref("application-snapshot-request"),
            FIRST_INDEX,
        )]),
    };
    snapshot.snapshot_ref = snapshot_ref(&snapshot).expect("snapshot identity");

    let receipt = port.restore_snapshot(&snapshot).expect("application snapshot restore");
    assert!(receipt.starts_with("blake3:"));
    assert_eq!(port.last_applied_index(), FIRST_INDEX);
    assert_eq!(port.handler().calls, 1);
    let duplicate = port.restore_snapshot(&snapshot).expect_err("duplicate snapshot must deny");
    assert!(duplicate.to_string().contains("stale or duplicated"));
    assert_eq!(port.handler().calls, 1);
}

// r[verify molten.fabric_consistency.live_service_ports]
#[test]
fn application_denies_gap_and_handler_failure_without_advancing_index() {
    let schema_ref = super::tests::test_ref("application-command-schema-negative");
    let handler = RecordingBatchHandler::default();
    let mut gap_port = application(schema_ref.clone(), handler).expect("application port");
    let gap_error = gap_port.apply_committed(&[entry(SECOND_INDEX, &schema_ref)]).expect_err("gap must deny");
    assert!(gap_error.to_string().contains("noncontiguous"));
    assert_eq!(gap_port.handler().calls, 0);
    assert_eq!(gap_port.last_applied_index(), 0);

    let failing_handler = RecordingBatchHandler {
        fail: true,
        ..RecordingBatchHandler::default()
    };
    let mut failing_port = application(schema_ref.clone(), failing_handler).expect("failing application port");
    let failure = failing_port
        .apply_committed(&[entry(FIRST_INDEX, &schema_ref)])
        .expect_err("handler failure must retain index");
    assert!(failure.to_string().contains("injected application failure"));
    assert_eq!(failing_port.handler().calls, 1);
    assert_eq!(failing_port.last_applied_index(), 0);
}

// r[verify molten.fabric_consistency.live_service_ports]
#[test]
fn channel_control_publishes_bound_receipt_and_reports_closed_supervisor() {
    let (sender, mut receiver) = tokio::sync::mpsc::channel(CONTROL_TEST_CAPACITY);
    let config = control_config();
    let mut port = ChannelReplicaPort::new(config.clone(), sender).expect("control port");
    let request_ref = super::tests::test_ref("proposal-control-request");
    let receipt_ref = port
        .proposal_outcome(&request_ref, ProposalDisposition::Committed, Some(FIRST_INDEX))
        .expect("proposal observation");
    let observation = receiver.try_recv().expect("supervision observation");
    assert_eq!(observation.receipt_ref, receipt_ref);
    assert!(matches!(observation.kind, ReplicaObservationKind::Proposal {
        disposition: ProposalDisposition::Committed,
        committed_index: Some(FIRST_INDEX),
        ..
    }));

    drop(receiver);
    let error = port.lifecycle_changed(ReplicaLifecycle::Draining).expect_err("closed supervisor must fail");
    assert!(error.to_string().contains("receiver is unavailable"));
}

// r[verify molten.fabric_consistency.live_service_ports]
#[test]
fn full_supervision_queue_denies_publication_without_enqueueing() {
    let (sender, mut receiver) = tokio::sync::mpsc::channel(CONTROL_TEST_CAPACITY);
    let mut port = ChannelReplicaPort::new(control_config(), sender).expect("control port");
    let receipt_refs = (0..CONTROL_TEST_CAPACITY)
        .map(|_| port.lifecycle_changed(ReplicaLifecycle::Draining).expect("observation within capacity"))
        .collect::<Vec<_>>();
    assert_eq!(receiver.len(), CONTROL_TEST_CAPACITY);

    let error = port.lifecycle_changed(ReplicaLifecycle::Stopped).expect_err("full supervision queue must deny");
    assert!(error.to_string().contains("supervision queue is full"), "unexpected error: {error}");
    assert_eq!(receiver.len(), CONTROL_TEST_CAPACITY);
    for receipt_ref in receipt_refs {
        let observation = receiver.try_recv().expect("queued observation");
        assert_eq!(observation.receipt_ref, receipt_ref);
        assert_eq!(observation.kind, ReplicaObservationKind::Lifecycle {
            lifecycle: ReplicaLifecycle::Draining,
        });
    }
    assert!(receiver.try_recv().is_err());
}

// r[verify molten.fabric_consistency.live_service_ports]
#[test]
fn channel_control_denies_zero_generation_before_publication() {
    let (sender, _receiver) = tokio::sync::mpsc::channel(CONTROL_TEST_CAPACITY);
    let mut config = control_config();
    config.service_generation = 0;
    let result = ChannelReplicaPort::new(config, sender);
    let error = result.err().expect("zero generation must deny");
    assert!(error.to_string().contains("generation must be positive"));
}

fn application(
    schema_ref: String,
    handler: RecordingBatchHandler,
) -> crate::failures::Result<AdmittedReplicaPort<RecordingBatchHandler>> {
    AdmittedReplicaPort::new(
        ServiceReplicaConfig {
            group_binding_ref: super::tests::test_ref("application-group"),
            application_manifest_ref: super::tests::test_ref("application-manifest"),
            handler_ref: super::tests::test_ref("application-handler"),
            command_schema_refs: std::collections::BTreeSet::from([schema_ref]),
            initial_applied_index: 0,
        },
        handler,
    )
}

fn entry(index: u64, schema_ref: &str) -> ReplicatedEntry {
    ReplicatedEntry {
        index,
        term: SERVICE_GENERATION,
        request_ref: super::tests::test_ref(&format!("application-request-{index}")),
        command_ref: super::tests::test_ref(&format!("application-command-{index}")),
        command_schema_ref: schema_ref.to_string(),
    }
}

fn control_config() -> ReplicaConfig {
    ReplicaConfig {
        service_id: "raft-service".to_string(),
        service_generation: SERVICE_GENERATION,
        supervision_ref: super::tests::test_ref("raft-supervision-binding"),
    }
}

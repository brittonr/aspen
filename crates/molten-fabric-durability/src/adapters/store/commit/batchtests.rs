// r[verify molten.consensus.raft_group_commit_and_pipelined_fanout]

#![cfg(test)]

use crate::adapters::*;

fn make_append(descriptor: &DurableNamespaceDescriptor, sequence: u64, payload: &[u8]) -> AppendRequest {
    AppendRequest {
        adapter_id: descriptor.adapter_id.clone(),
        namespace_id: descriptor.namespace_id.clone(),
        generation: descriptor.generation,
        expected_sequence: sequence,
        value: payload.to_vec(),
        value_ref: blake3_ref(payload),
        durability: DurabilityLevel::MachineLoss,
    }
}

fn make_put(descriptor: &DurableNamespaceDescriptor, key: &[u8], value: &[u8]) -> AtomicBatchRequest {
    AtomicBatchRequest {
        domain: descriptor.atomicity_domain.clone(),
        generation: descriptor.generation,
        mutations: vec![OrderedMutation::Put {
            key: key.to_vec(),
            value: value.to_vec(),
            value_ref: blake3_ref(value),
            precondition: ValuePrecondition::Missing,
        }],
        durability: DurabilityLevel::MachineLoss,
    }
}

fn open_fault_adapter(workspace: &std::path::Path, disk: &crate::tests::FaultDisk) -> RedbDurableStateAdapter {
    RedbDurableStateAdapter::open_with(
        workspace,
        crate::tests::profile(DurableAdapterKind::LiveRedb),
        crate::tests::descriptor(),
        disk.source(),
        PublicationSource::Linux,
    )
    .expect("open fault-disk adapter")
}

#[test]
fn rejects_volatile_pre_vote_and_empty_or_oversized_batches() {
    let workspace = crate::test_support::process_workspace("step-neg-a").expect("workspace");
    let descriptor = crate::tests::descriptor();
    let mut adapter = RedbDurableStateAdapter::open(
        &workspace,
        crate::tests::profile(DurableAdapterKind::LiveRedb),
        descriptor.clone(),
    )
    .expect("open adapter");

    let pre_vote = DurableStepBatch {
        round_durability: ConsensusRoundPersistence::VolatilePreVote,
        hard_state: Some(DurableHardState {
            current_term: 4,
            voted_for: Some("candidate-a".to_owned()),
            commit_index: 0,
            fencing_token: 4,
        }),
        appends: vec![make_append(&descriptor, 0, b"pre-vote-entry")],
        ordered_batch: None,
        snapshot: None,
        durability: DurabilityLevel::MachineLoss,
    };
    assert!(adapter.commit_step_batch(&pre_vote).is_err(), "volatile PreVote must fail closed");
    assert_eq!(adapter.read_hard_state().expect("hard state"), None);

    let empty = DurableStepBatch {
        round_durability: ConsensusRoundPersistence::DurableStep,
        hard_state: None,
        appends: Vec::new(),
        ordered_batch: None,
        snapshot: None,
        durability: DurabilityLevel::MachineLoss,
    };
    assert!(adapter.commit_step_batch(&empty).is_err(), "empty batch must fail closed");

    let oversized_count = usize::try_from(MAX_DURABLE_STEP_APPENDS).expect("fits usize") + 1;
    let oversized_appends = (0..oversized_count)
        .map(|index| make_append(&descriptor, u64::try_from(index).expect("fits u64"), b"x"))
        .collect::<Vec<_>>();
    let oversized = DurableStepBatch {
        round_durability: ConsensusRoundPersistence::DurableStep,
        hard_state: None,
        appends: oversized_appends,
        ordered_batch: None,
        snapshot: None,
        durability: DurabilityLevel::MachineLoss,
    };
    assert!(adapter.commit_step_batch(&oversized).is_err(), "oversized batch must fail closed");
    assert!(adapter.state().durable_log.is_empty());
}

#[test]
fn rejects_corrupt_digests_empty_vote_and_non_machine_loss_mode() {
    let workspace = crate::test_support::process_workspace("step-neg-b").expect("workspace");
    let descriptor = crate::tests::descriptor();
    let mut adapter = RedbDurableStateAdapter::open(
        &workspace,
        crate::tests::profile(DurableAdapterKind::LiveRedb),
        descriptor.clone(),
    )
    .expect("open adapter");

    let mut corrupt_append = make_append(&descriptor, 0, b"real-entry");
    corrupt_append.value_ref = blake3_ref(b"different-payload");
    let corrupt_batch = DurableStepBatch {
        round_durability: ConsensusRoundPersistence::DurableStep,
        hard_state: None,
        appends: vec![corrupt_append],
        ordered_batch: None,
        snapshot: None,
        durability: DurabilityLevel::MachineLoss,
    };
    assert!(adapter.commit_step_batch(&corrupt_batch).is_err(), "corrupt append digest must fail closed");

    let bad_vote = DurableStepBatch {
        round_durability: ConsensusRoundPersistence::DurableStep,
        hard_state: Some(DurableHardState {
            current_term: 1,
            voted_for: Some(String::new()),
            commit_index: 0,
            fencing_token: 1,
        }),
        appends: Vec::new(),
        ordered_batch: None,
        snapshot: None,
        durability: DurabilityLevel::MachineLoss,
    };
    assert!(adapter.commit_step_batch(&bad_vote).is_err(), "empty voted_for must fail closed");

    let weak_durability = DurableStepBatch {
        round_durability: ConsensusRoundPersistence::DurableStep,
        hard_state: None,
        appends: vec![make_append(&descriptor, 0, b"buffered-entry")],
        ordered_batch: None,
        snapshot: None,
        durability: DurabilityLevel::Buffered,
    };
    assert!(adapter.commit_step_batch(&weak_durability).is_err(), "non-MachineLoss batch must fail closed");
    assert!(adapter.state().durable_log.is_empty());
}

#[test]
fn coalesced_steps_persist_atomically_in_one_redb_transaction() {
    let workspace = crate::test_support::process_workspace("step-coalesce").expect("workspace");
    let profile = crate::tests::profile(DurableAdapterKind::LiveRedb);
    let descriptor = crate::tests::descriptor();

    let batch_one = DurableStepBatch {
        round_durability: ConsensusRoundPersistence::DurableStep,
        hard_state: Some(DurableHardState {
            current_term: 5,
            voted_for: Some("leader-1".to_owned()),
            commit_index: 0,
            fencing_token: 50,
        }),
        appends: vec![make_append(&descriptor, 0, b"proposal-0")],
        ordered_batch: Some(make_put(&descriptor, b"k:0", b"v:0")),
        snapshot: None,
        durability: DurabilityLevel::MachineLoss,
    };
    let batch_two = DurableStepBatch {
        round_durability: ConsensusRoundPersistence::DurableStep,
        hard_state: Some(DurableHardState {
            current_term: 5,
            voted_for: Some("leader-1".to_owned()),
            commit_index: 1,
            fencing_token: 51,
        }),
        appends: vec![make_append(&descriptor, 1, b"proposal-1")],
        ordered_batch: Some(make_put(&descriptor, b"k:1", b"v:1")),
        snapshot: None,
        durability: DurabilityLevel::MachineLoss,
    };

    {
        let mut adapter =
            RedbDurableStateAdapter::open(&workspace, profile.clone(), descriptor.clone()).expect("open adapter");
        let receipt = adapter.commit_coalesced_steps(&[batch_one, batch_two]).expect("coalesced group commit succeeds");
        assert_eq!(receipt.redb_transactions, 1);
        assert_eq!(receipt.committed_log_records, 2);
        assert_eq!(receipt.committed_ordered_mutations, 2);
    }

    let reopened = RedbDurableStateAdapter::open(&workspace, profile, descriptor).expect("reopen adapter");
    assert_eq!(reopened.state().durable_log.len(), 2);
    assert!(reopened.state().ordered.contains_key(b"k:0".as_slice()));
    assert!(reopened.state().ordered.contains_key(b"k:1".as_slice()));
    let hs = reopened.read_hard_state().expect("hard state").expect("present");
    assert_eq!(hs.current_term, 5);
    assert_eq!(hs.commit_index, 1);
}

#[test]
fn crash_prefixes_never_tear_hard_state_and_log() {
    let workspace = crate::test_support::process_workspace("step-crash-prefix").expect("workspace");
    let descriptor = crate::tests::descriptor();
    let disk = crate::tests::FaultDisk::default();

    let step_one_hs = DurableHardState {
        current_term: 2,
        voted_for: Some("replica-a".to_owned()),
        commit_index: 0,
        fencing_token: 20,
    };
    let step_one = DurableStepBatch {
        round_durability: ConsensusRoundPersistence::DurableStep,
        hard_state: Some(step_one_hs.clone()),
        appends: vec![make_append(&descriptor, 0, b"committed-step-1")],
        ordered_batch: Some(make_put(&descriptor, b"kv:1", b"val-1")),
        snapshot: None,
        durability: DurabilityLevel::MachineLoss,
    };

    let mut adapter = open_fault_adapter(&workspace, &disk);
    assert_eq!(adapter.commit_step_batch(&step_one).expect("step 1").redb_transactions, 1);

    let after_one = open_fault_adapter(&workspace, &disk.power_loss_image())
        .reopen_and_reconcile(ReconciliationReference::SelfConsistent)
        .expect("reconcile step 1");
    assert_eq!(after_one.state().durable_log.len(), 1);
    assert_eq!(after_one.read_hard_state().expect("hs"), Some(step_one_hs.clone()));

    let step_two = DurableStepBatch {
        round_durability: ConsensusRoundPersistence::DurableStep,
        hard_state: Some(DurableHardState {
            current_term: 3,
            voted_for: Some("replica-b".to_owned()),
            commit_index: 1,
            fencing_token: 30,
        }),
        appends: vec![make_append(&descriptor, 1, b"uncertain-step-2")],
        ordered_batch: Some(make_put(&descriptor, b"kv:2", b"val-2")),
        snapshot: None,
        durability: DurabilityLevel::MachineLoss,
    };
    disk.fail_syncs(crate::tests::SyncFailureMode::Failing);
    assert!(adapter.commit_step_batch(&step_two).is_err());
    assert_eq!(adapter.health(), AdapterHealth::Quarantined(QuarantineReason::OutcomeUnknown));

    let after_crash = open_fault_adapter(&workspace, &disk.power_loss_image())
        .reopen_and_reconcile(ReconciliationReference::SelfConsistent)
        .expect("reconcile after mid-commit crash");
    assert_eq!(after_crash.state().durable_log.len(), 1);
    assert!(!after_crash.state().ordered.contains_key(b"kv:2".as_slice()));
    assert_eq!(after_crash.read_hard_state().expect("hs after crash"), Some(step_one_hs));
}

//! Client-sequence idempotency: replays, conflicting and stale duplicates, malformed commands, and
//! generated logs that two runtimes commit identically.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::roster::ConsensusEngineRead;

const STALE_RAFT_SEQUENCE_BEFORE_INITIAL: u64 = 0;
const GENERATED_RAFT_MIN_COMMANDS: u64 = 1;
const GENERATED_RAFT_MAX_COMMANDS: u64 = 4;

fn propose(
    runtime: &mut crate::roster::ControlRegistryRuntime,
    envelope: &molten_preserves_core::model::PackedValue,
) -> crate::roster::ControlRegistryProposal {
    crate::roster::propose_control_registry_command(runtime, envelope, &super::support::LabelScreen).expect("proposal")
}

fn assert_matching_pass(
    left: &crate::roster::ControlRegistryRuntime,
    right: &crate::roster::ControlRegistryRuntime,
    left_result: &crate::roster::ControlRegistryProposal,
    right_result: &crate::roster::ControlRegistryProposal,
) {
    // r[verify molten.consensus_state_machine_proof.registry_log_determinism]
    assert_eq!(left_result.decision, super::support::RAFT_DECISION_PASS);
    assert_eq!(right_result.decision, super::support::RAFT_DECISION_PASS);
    let left_entry = left_result.log_entry.as_ref().expect("left log entry");
    let right_entry = right_result.log_entry.as_ref().expect("right log entry");
    assert_eq!(left.state.state_ref, right.state.state_ref);
    assert_eq!(left_entry.entry_ref, right_entry.entry_ref);
    assert_eq!(left_result.commit_receipt.receipt_ref, right_result.commit_receipt.receipt_ref);
    assert_eq!(left_result.registry_receipt.receipt_ref, right_result.registry_receipt.receipt_ref);
    assert_eq!(left_result.commit_receipt.log_entry_ref.as_deref(), Some(left_entry.entry_ref.as_str()));
    assert_eq!(right_result.commit_receipt.log_entry_ref.as_deref(), Some(right_entry.entry_ref.as_str()));
}

#[hegel::test(test_cases = 16)]
fn hegel_raft_control_registry_generated_logs_match_after_each_commit(tc: hegel::TestCase) {
    // r[verify molten.consensus_state_machine_proof.registry_log_determinism]
    let generator = hegel::generators::integers::<u64>()
        .min_value(GENERATED_RAFT_MIN_COMMANDS)
        .max_value(GENERATED_RAFT_MAX_COMMANDS);
    let command_count = usize::try_from(tc.draw(generator)).expect("command count");
    let mut left = super::support::fresh_runtime();
    let mut right = super::support::fresh_runtime();
    for (index, sequence) in (0..command_count).zip(super::support::RAFT_TEST_INITIAL_SEQUENCE..) {
        let command = super::support::command_for_receipt_index(super::support::ReceiptIndexCommand {
            name: &format!("scope-{index}"),
            target_label: &format!("target-{index}"),
        });
        let envelope = super::support::envelope_for(&left, "client:generated-raft-log", sequence, command);
        let left_result = propose(&mut left, &envelope);
        let right_result = propose(&mut right, &envelope);
        assert_matching_pass(&left, &right, &left_result, &right_result);
        assert_eq!(left.committed_index, right.committed_index);
        assert_eq!(left.log_entries.len(), right.log_entries.len());
        assert_eq!(left.commit_receipts.len(), right.commit_receipts.len());
        assert_eq!(left.registry_receipts.len(), right.registry_receipts.len());
    }
}

fn duplicate_proof_envelope(
    runtime: &crate::roster::ControlRegistryRuntime,
    sequence: u64,
    entry: super::support::ReceiptIndexCommand<'_>,
) -> molten_preserves_core::model::PackedValue {
    super::support::envelope_for(
        runtime,
        "client:duplicate-proof",
        sequence,
        super::support::command_for_receipt_index(entry),
    )
}

/// A duplicate-sequence proposal is denied without a log entry and without advancing state or the
/// log.
fn assert_duplicate_denied_without_advance(
    runtime: &mut crate::roster::ControlRegistryRuntime,
    envelope: &molten_preserves_core::model::PackedValue,
    mark: &super::support::RuntimeMark,
) {
    let proposal = propose(runtime, envelope);
    assert!(proposal.duplicate);
    assert_eq!(proposal.decision, super::support::RAFT_DECISION_DENY);
    assert!(proposal.log_entry.is_none());
    mark.assert_state_and_log_unchanged(runtime);
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn raft_control_registry_duplicate_and_negative_inputs_do_not_advance() {
    // r[verify molten.consensus_state_machine_proof.duplicate_client_sequence]
    let mut runtime = super::support::fresh_runtime();
    let first_sequence = super::support::RAFT_TEST_INITIAL_SEQUENCE;
    let first_envelope = duplicate_proof_envelope(&runtime, first_sequence, super::support::ReceiptIndexCommand {
        name: "duplicate-scope",
        target_label: "duplicate-target-v1",
    });
    let first = propose(&mut runtime, &first_envelope);
    assert_eq!(first.decision, super::support::RAFT_DECISION_PASS);
    let after_first = super::support::RuntimeMark::of(&runtime);

    let replay = propose(&mut runtime, &first_envelope);
    assert!(replay.duplicate);
    assert_eq!(replay.decision, super::support::RAFT_DECISION_PASS);
    assert_eq!(replay.registry_receipt.receipt_ref, first.registry_receipt.receipt_ref);
    after_first.assert_all_unchanged(&runtime);

    let conflicting = duplicate_proof_envelope(&runtime, first_sequence, super::support::ReceiptIndexCommand {
        name: "duplicate-scope",
        target_label: "duplicate-target-v2",
    });
    let conflict = propose(&mut runtime, &conflicting);
    assert!(conflict.duplicate);
    assert_eq!(conflict.decision, super::support::RAFT_DECISION_DENY);
    assert_eq!(conflict.registry_receipt.decision, super::support::RAFT_DECISION_DENY);
    assert!(conflict.log_entry.is_none());
    after_first.assert_state_and_log_unchanged(&runtime);
    let diagnostics = conflict.registry_receipt.diagnostics.join(";");
    assert!(diagnostics.contains("conflicting duplicate client sequence"));

    let second_envelope = duplicate_proof_envelope(&runtime, first_sequence + 1, super::support::ReceiptIndexCommand {
        name: "later-scope",
        target_label: "later-target",
    });
    assert_eq!(propose(&mut runtime, &second_envelope).decision, super::support::RAFT_DECISION_PASS);
    let after_second = super::support::RuntimeMark::of(&runtime);
    assert_old_sequences_replay_or_deny(&mut runtime, &first_envelope, &first, &after_second);

    let malformed_payload =
        molten_preserves_core::build::record("mystery-raft-payload-v1", vec![molten_preserves_core::build::string(
            "malformed",
        )]);
    let malformed_envelope =
        super::support::envelope_for(&runtime, "client:malformed-command", first_sequence + 2, malformed_payload);
    let malformed = propose(&mut runtime, &malformed_envelope);
    assert_eq!(malformed.decision, super::support::RAFT_DECISION_DENY);
    after_second.assert_all_unchanged(&runtime);
    assert!(malformed.registry_receipt.diagnostics.join(";").contains("unknown Raft command schema"));

    assert_linearizable_read_and_unsupported_state_machine_denied(&runtime);
}

/// After a later sequence commits, the first envelope still replays, while a conflicting reuse of
/// the first sequence and an unseen sequence below it are both denied.
fn assert_old_sequences_replay_or_deny(
    runtime: &mut crate::roster::ControlRegistryRuntime,
    first_envelope: &molten_preserves_core::model::PackedValue,
    first: &crate::roster::ControlRegistryProposal,
    mark: &super::support::RuntimeMark,
) {
    let old_replay = propose(runtime, first_envelope);
    assert!(old_replay.duplicate);
    assert_eq!(old_replay.decision, super::support::RAFT_DECISION_PASS);
    assert_eq!(old_replay.registry_receipt.receipt_ref, first.registry_receipt.receipt_ref);
    assert!(old_replay.log_entry.is_none());
    mark.assert_all_unchanged(runtime);

    let old_conflict = duplicate_proof_envelope(
        runtime,
        super::support::RAFT_TEST_INITIAL_SEQUENCE,
        super::support::ReceiptIndexCommand {
            name: "duplicate-scope",
            target_label: "duplicate-target-v3",
        },
    );
    assert_duplicate_denied_without_advance(runtime, &old_conflict, mark);
    let stale_unseen =
        duplicate_proof_envelope(runtime, STALE_RAFT_SEQUENCE_BEFORE_INITIAL, super::support::ReceiptIndexCommand {
            name: "stale-scope",
            target_label: "stale-target",
        });
    assert_duplicate_denied_without_advance(runtime, &stale_unseen, mark);
}

/// The in-process registry refuses a linearizable read, and a group manifest naming an unsupported
/// state machine is refused.
fn assert_linearizable_read_and_unsupported_state_machine_denied(runtime: &crate::roster::ControlRegistryRuntime) {
    // r[verify molten.consensus.linearizable_reads]
    let linearizable = crate::roster::RaftControlPlaneEngine
        .read(&crate::roster::ControlRegistryReadInput {
            runtime,
            read_consistency_mode: crate::vocab::READ_CONSISTENCY_LINEARIZABLE.to_owned(),
            namespace: "receipt-index".to_owned(),
            name: "duplicate-scope".to_owned(),
            authority_refs: super::support::auth(),
            resource_refs: super::support::resources(),
        })
        .expect("linearizable read");
    assert_eq!(linearizable.decision, super::support::RAFT_DECISION_DENY);
    assert_eq!(linearizable.diagnostics, vec![
        crate::roster::IN_PROCESS_REGISTRY_LINEARIZABLE_UNSUPPORTED.to_owned()
    ]);
    let fields = crate::roster::lookup::read_receipt_fields(&linearizable.value).expect("read fields");
    assert!(fields.committed_read_predicate_ref.is_none());

    let wrong_state_machine_manifest =
        crate::roster::raft_group_manifest_value(&crate::roster::RaftGroupManifestInput {
            group_id: crate::roster::DEFAULT_GROUP_ID.to_owned(),
            members: vec![super::support::test_ref("member-a")],
            state_machine: "unsupported-state-machine".to_owned(),
            command_schemas: crate::roster::allowed_command_schemas().iter().map(|value| (*value).to_owned()).collect(),
            read_mode: crate::roster::READ_MODE_READ_INDEX.to_owned(),
            snapshot_policy_ref: super::support::test_ref("snapshot-policy"),
            policy_refs: vec![super::support::test_ref("policy")],
            resource_refs: vec![super::support::test_ref("resource")],
        })
        .expect("wrong state machine manifest");
    let error =
        crate::roster::new_control_registry_runtime(&wrong_state_machine_manifest).expect_err("state machine denial");
    assert_eq!(
        error.to_string(),
        "unsupported raft state machine unsupported-state-machine; expected control-registry-v1"
    );
}

//! Proposals: set and remove commands, the command screen, and the pure transition core.

use crate::registry::CommandScreen;
use crate::registry::ConsensusEngineProposal;
use crate::registry::ControlPlaneConsensusEngine;
use crate::registry::ENGINE_CAPABILITY_RECOVERY;
use crate::registry::RaftControlPlaneEngine;
use crate::registry::find_entry;
use crate::registry::parse_control_registry_command;
use crate::registry::parse_raft_command_envelope;
use crate::registry::propose_control_registry_command;
use crate::registry::propose_control_registry_transition_core;
use crate::registry::unsupported_consensus_capability;

/// Flags every command, to show the screen is never consulted for a parsed command.
struct FlagEverything;

impl CommandScreen for FlagEverything {
    fn carries_non_control_plane_payload(&self, _command: &molten_preserves_core::model::PackedValue) -> bool {
        true
    }
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn registry_updates_remove_and_duplicate_sequences_are_idempotent() {
    let mut runtime = super::support::fresh_runtime();
    let command =
        super::support::command_value("set-artifact-name", "artifact-name", "calculator", Some("artifact-v1"));
    let envelope = super::support::envelope_for(&runtime, "client:one", 7, command);
    let first = propose_control_registry_command(&mut runtime, &envelope, &super::support::LabelScreen)
        .expect("first proposal");
    assert_eq!(first.decision, "pass");
    let state_after_first = runtime.state.state_ref.clone();
    let duplicate =
        propose_control_registry_command(&mut runtime, &envelope, &super::support::LabelScreen).expect("duplicate");
    assert_eq!(duplicate.decision, "pass");
    assert!(duplicate.duplicate);
    assert_eq!(duplicate.registry_receipt.receipt_ref, first.registry_receipt.receipt_ref);
    assert_eq!(runtime.state.state_ref, state_after_first);
    assert_eq!(runtime.log_entries.len(), 1);
    assert!(find_entry(&runtime.state, "artifact-name", "calculator").is_some());

    let remove = super::support::command_value("remove", "artifact-name", "calculator", None);
    let envelope = super::support::envelope_for(&runtime, "client:one", 8, remove);
    propose_control_registry_command(&mut runtime, &envelope, &super::support::LabelScreen).expect("remove proposal");
    assert!(find_entry(&runtime.state, "artifact-name", "calculator").is_none());
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn actor_messages_and_missing_authority_do_not_append() {
    let mut runtime = super::support::fresh_runtime();
    let actor_message =
        molten_preserves_core::build::record("actor-message-v1", vec![molten_preserves_core::build::string("hello")]);
    let envelope = super::support::envelope_for(&runtime, "client:bad", 1, actor_message);
    let denied = propose_control_registry_command(&mut runtime, &envelope, &super::support::LabelScreen)
        .expect("deny actor message");
    assert_eq!(denied.decision, "deny");
    assert!(denied.log_entry.is_none());
    assert!(runtime.log_entries.is_empty());
    assert!(denied.registry_receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("non-control")));

    let command = super::support::command_value("set-policy-version", "policy", "runtime", Some("policy"));
    let envelope = super::support::envelope_with_authority(&runtime, "client:missing-auth", 2, command, Vec::new());
    let denied = propose_control_registry_command(&mut runtime, &envelope, &super::support::LabelScreen)
        .expect("deny authority");
    assert_eq!(denied.decision, "deny");
    assert!(denied.log_entry.is_none());
    assert!(runtime.log_entries.is_empty());
    assert!(denied.registry_receipt.diagnostics.contains(&"missing proposal authority evidence".to_owned()));
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn the_command_screen_classifies_only_commands_that_do_not_parse() {
    let mut runtime = super::support::fresh_runtime();
    let command = super::support::command_value("set-policy-version", "policy", "runtime", Some("policy"));
    let envelope = super::support::envelope_for(&runtime, "client:screen", 1, command);
    let admitted = propose_control_registry_command(&mut runtime, &envelope, &FlagEverything).expect("admitted");
    assert_eq!(admitted.decision, "pass");

    let payload =
        molten_preserves_core::build::record("mystery-payload-v1", vec![molten_preserves_core::build::string("x")]);
    let flagged = super::support::envelope_for(&runtime, "client:screen", 2, payload.clone());
    let flagged = propose_control_registry_transition_core(&runtime, &flagged, &FlagEverything).expect("flagged");
    assert_eq!(flagged.proposal.registry_receipt.diagnostics, vec![
        "non-control-plane payload rejected from Raft".to_owned()
    ]);
    let unknown = super::support::envelope_for(&runtime, "client:screen", 2, payload);
    let unknown =
        propose_control_registry_transition_core(&runtime, &unknown, &super::support::LabelScreen).expect("unknown");
    assert_eq!(unknown.proposal.registry_receipt.diagnostics, vec!["unknown Raft command schema".to_owned()]);
}

#[test]
fn pure_transition_core_denies_invalid_command_without_mutating_runtime() {
    let runtime = super::support::fresh_runtime();
    let prior_state_ref = runtime.state.state_ref.clone();
    let prior_committed_index = runtime.committed_index;
    let actor_message =
        molten_preserves_core::build::record("actor-message-v1", vec![molten_preserves_core::build::string("hello")]);
    let envelope = super::support::envelope_for(&runtime, "client:pure-bad", 1, actor_message);
    let transition = propose_control_registry_transition_core(&runtime, &envelope, &super::support::LabelScreen)
        .expect("pure deny transition");
    assert_eq!(transition.proposal.decision, "deny");
    assert!(transition.state_after.is_none());
    assert_eq!(runtime.state.state_ref, prior_state_ref);
    assert_eq!(runtime.committed_index, prior_committed_index);
    assert!(runtime.log_entries.is_empty());
}

#[test]
fn consensus_capability_traits_and_unsupported_denials_are_explicit() {
    let mut runtime = super::support::fresh_runtime();
    let command = super::support::command_value("set-policy-version", "policy", "runtime", Some("policy"));
    let envelope = super::support::envelope_for(&runtime, "client:trait", 1, command);
    let engine = RaftControlPlaneEngine;
    let transition = engine
        .propose_transition(&runtime, &envelope, &super::support::LabelScreen)
        .expect("trait transition");
    assert_eq!(transition.proposal.decision, "pass");
    assert!(transition.state_after.is_some());
    assert!(runtime.log_entries.is_empty());
    let proposal = engine.propose(&mut runtime, &envelope, &super::support::LabelScreen).expect("trait proposal");
    assert_eq!(proposal.decision, "pass");
    assert_eq!(runtime.log_entries.len(), 1);
    let error = unsupported_consensus_capability("read-only-test-engine", ENGINE_CAPABILITY_RECOVERY)
        .expect_err("unsupported recovery denies");
    assert_eq!(error.to_string(), "consensus engine read-only-test-engine does not support capability recovery");
}

#[hegel::test(test_cases = 16)]
fn hegel_bounded_registry_logs_are_deterministic_and_control_only(tc: hegel::TestCase) {
    let command_count =
        usize::try_from(tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(4))).expect("count");
    let mut left = super::support::fresh_runtime();
    let mut right = super::support::fresh_runtime();
    for index in 0..command_count {
        let command = super::support::command_for_receipt_index(&format!("scope-{index}"), &format!("target-{index}"));
        let sequence = u64::try_from(index + 1).expect("sequence");
        let envelope = super::support::envelope_for(&left, "client:property", sequence, command);
        let left_result =
            propose_control_registry_command(&mut left, &envelope, &super::support::LabelScreen).expect("left");
        let right_result =
            propose_control_registry_command(&mut right, &envelope, &super::support::LabelScreen).expect("right");
        assert_eq!(left_result.decision, "pass");
        assert_eq!(left_result.registry_receipt.receipt_ref, right_result.registry_receipt.receipt_ref);
    }
    assert_eq!(left.state.state_ref, right.state.state_ref);
    assert_eq!(left.log_entries.len(), command_count);
    for entry in &left.log_entries {
        let envelope = parse_raft_command_envelope(&entry.command).expect("entry command envelope");
        assert!(parse_control_registry_command(&envelope.command).is_ok());
    }
}

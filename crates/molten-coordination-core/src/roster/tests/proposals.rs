//! Proposals: set and remove commands, the command screen, and the pure transition core.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::roster::CommandScreen;
use crate::roster::ConsensusEngineProposal;
use crate::roster::ControlPlaneConsensusEngine;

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
    let command = super::support::command_value(super::support::CommandSpec {
        operation: "set-artifact-name",
        namespace: "artifact-name",
        name: "calculator",
        target: Some("artifact-v1"),
    });
    let envelope = super::support::envelope_for(&runtime, "client:one", 7, command);
    let first = crate::roster::propose_control_registry_command(&mut runtime, &envelope, &super::support::LabelScreen)
        .expect("first proposal");
    assert_eq!(first.decision, "pass");
    let state_after_first = runtime.state.state_ref.clone();
    let duplicate =
        crate::roster::propose_control_registry_command(&mut runtime, &envelope, &super::support::LabelScreen)
            .expect("duplicate");
    assert_eq!(duplicate.decision, "pass");
    assert!(duplicate.duplicate);
    assert_eq!(duplicate.registry_receipt.receipt_ref, first.registry_receipt.receipt_ref);
    assert_eq!(runtime.state.state_ref, state_after_first);
    assert_eq!(runtime.log_entries.len(), 1);
    assert!(
        crate::roster::find_entry(&runtime.state, crate::roster::RegistryEntryKey {
            namespace: "artifact-name",
            name: "calculator",
        })
        .is_some()
    );

    let remove = super::support::command_value(super::support::CommandSpec {
        operation: "remove",
        namespace: "artifact-name",
        name: "calculator",
        target: None,
    });
    let envelope = super::support::envelope_for(&runtime, "client:one", 8, remove);
    crate::roster::propose_control_registry_command(&mut runtime, &envelope, &super::support::LabelScreen)
        .expect("remove proposal");
    assert!(
        crate::roster::find_entry(&runtime.state, crate::roster::RegistryEntryKey {
            namespace: "artifact-name",
            name: "calculator",
        })
        .is_none()
    );
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn actor_messages_and_missing_authority_do_not_append() {
    let mut runtime = super::support::fresh_runtime();
    let actor_message =
        molten_preserves_core::build::record("actor-message-v1", vec![molten_preserves_core::build::string("hello")]);
    let envelope = super::support::envelope_for(&runtime, "client:bad", 1, actor_message);
    let denied = crate::roster::propose_control_registry_command(&mut runtime, &envelope, &super::support::LabelScreen)
        .expect("deny actor message");
    assert_eq!(denied.decision, "deny");
    assert!(denied.log_entry.is_none());
    assert!(runtime.log_entries.is_empty());
    assert!(denied.registry_receipt.diagnostics.iter().any(|diagnostic| diagnostic.contains("non-control")));

    let command = super::support::command_value(super::support::CommandSpec {
        operation: "set-policy-version",
        namespace: "policy",
        name: "runtime",
        target: Some("policy"),
    });
    let envelope = super::support::envelope_with_authority(&runtime, "client:missing-auth", 2, command, Vec::new());
    let denied = crate::roster::propose_control_registry_command(&mut runtime, &envelope, &super::support::LabelScreen)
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
    let command = super::support::command_value(super::support::CommandSpec {
        operation: "set-policy-version",
        namespace: "policy",
        name: "runtime",
        target: Some("policy"),
    });
    let envelope = super::support::envelope_for(&runtime, "client:screen", 1, command);
    let admitted =
        crate::roster::propose_control_registry_command(&mut runtime, &envelope, &FlagEverything).expect("admitted");
    assert_eq!(admitted.decision, "pass");

    let payload =
        molten_preserves_core::build::record("mystery-payload-v1", vec![molten_preserves_core::build::string("x")]);
    let flagged = super::support::envelope_for(&runtime, "client:screen", 2, payload.clone());
    let flagged = crate::roster::propose_control_registry_transition_kernel(&runtime, &flagged, &FlagEverything)
        .expect("flagged");
    assert_eq!(flagged.proposal.registry_receipt.diagnostics, vec![
        "non-control-plane payload rejected from Raft".to_owned()
    ]);
    let unknown = super::support::envelope_for(&runtime, "client:screen", 2, payload);
    let unknown =
        crate::roster::propose_control_registry_transition_kernel(&runtime, &unknown, &super::support::LabelScreen)
            .expect("unknown");
    assert_eq!(unknown.proposal.registry_receipt.diagnostics, vec!["unknown Raft command schema".to_owned()]);
}

#[test]
fn pure_transition_kernel_denies_invalid_command_without_mutating_runtime() {
    let runtime = super::support::fresh_runtime();
    let prior_state_ref = runtime.state.state_ref.clone();
    let prior_committed_index = runtime.committed_index;
    let actor_message =
        molten_preserves_core::build::record("actor-message-v1", vec![molten_preserves_core::build::string("hello")]);
    let envelope = super::support::envelope_for(&runtime, "client:pure-bad", 1, actor_message);
    let transition =
        crate::roster::propose_control_registry_transition_kernel(&runtime, &envelope, &super::support::LabelScreen)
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
    let command = super::support::command_value(super::support::CommandSpec {
        operation: "set-policy-version",
        namespace: "policy",
        name: "runtime",
        target: Some("policy"),
    });
    let envelope = super::support::envelope_for(&runtime, "client:trait", 1, command);
    let engine = crate::roster::RaftControlPlaneEngine;
    let transition = engine
        .propose_transition(&runtime, &envelope, &super::support::LabelScreen)
        .expect("trait transition");
    assert_eq!(transition.proposal.decision, "pass");
    assert!(transition.state_after.is_some());
    assert!(runtime.log_entries.is_empty());
    let proposal = engine.propose(&mut runtime, &envelope, &super::support::LabelScreen).expect("trait proposal");
    assert_eq!(proposal.decision, "pass");
    assert_eq!(runtime.log_entries.len(), 1);
    let error = crate::roster::unsupported_consensus_capability(crate::roster::UnsupportedCapabilityInput {
        engine_profile: "read-only-test-engine",
        capability: crate::roster::ENGINE_CAPABILITY_RECOVERY,
    })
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
        let command = super::support::command_for_receipt_index(super::support::ReceiptIndexCommand {
            name: &format!("scope-{index}"),
            target_label: &format!("target-{index}"),
        });
        let sequence = u64::try_from(index + 1).expect("sequence");
        let envelope = super::support::envelope_for(&left, "client:property", sequence, command);
        let left_result =
            crate::roster::propose_control_registry_command(&mut left, &envelope, &super::support::LabelScreen)
                .expect("left");
        let right_result =
            crate::roster::propose_control_registry_command(&mut right, &envelope, &super::support::LabelScreen)
                .expect("right");
        assert_eq!(left_result.decision, "pass");
        assert_eq!(left_result.registry_receipt.receipt_ref, right_result.registry_receipt.receipt_ref);
    }
    assert_eq!(left.state.state_ref, right.state.state_ref);
    assert_eq!(left.log_entries.len(), command_count);
    for entry in &left.log_entries {
        let envelope = crate::roster::parse_raft_command_envelope(&entry.command).expect("entry command envelope");
        assert!(crate::roster::parse_control_registry_command(&envelope.command).is_ok());
    }
}

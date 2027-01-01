//! Sans-I/O transitions, shell drains, and replay fixtures over explicit inputs.

use super::support::*;
use crate::sansio::model::*;
use crate::sansio::*;

fn refs(byte: char) -> Vec<String> {
    vec![content_ref(byte)]
}

fn input() -> Input {
    Input {
        state: State {
            protocol_id: "node-control-sans-io-fixture".to_string(),
            phase: PHASE_ACTIVE.to_string(),
            state_ref: content_ref('1'),
            sequence: 1,
        },
        event: Event {
            event_kind: EVENT_MESSAGE.to_string(),
            message_ref: content_ref('2'),
            freshness_ref: content_ref('3'),
            sequence: 2,
            requires_authority: true,
            requires_policy: true,
            requires_replay: true,
            malformed: false,
        },
        facts: Facts {
            limit_profile_ref: content_ref('4'),
            authority_refs: refs('5'),
            policy_refs: refs('6'),
            replay_refs: refs('7'),
            resource_refs: refs('8'),
            effect_response_refs: refs('9'),
        },
    }
}

#[octet::sealed_enum]
#[derive(Clone, Copy)]
enum DrainFixture {
    AdmittedClean,
    UnadmittedSpeculative,
}

fn drain_input(transition: Transition, fixture: DrainFixture) -> ShellDrainInput {
    let is_admitted = matches!(fixture, DrainFixture::AdmittedClean);
    let is_speculative = matches!(fixture, DrainFixture::UnadmittedSpeculative);
    let admitted = |byte| if is_admitted { refs(byte) } else { Vec::new() };
    ShellDrainInput {
        transition,
        transport_admission_refs: admitted('a'),
        authority_admission_refs: admitted('b'),
        policy_admission_refs: admitted('c'),
        resource_admission_refs: admitted('d'),
        replay_admission_refs: admitted('e'),
        speculative_mutation_observed: is_speculative,
    }
}

// r[verify molten.runtime_patterns.sans_io_protocol_core]
// r[verify molten.runtime_patterns.sans_io_explicit_inputs]
// r[verify molten.runtime_patterns.sans_io_transition_outputs]
// r[verify molten.testing.sans_io_positive_negative_fixtures]
#[test]
fn same_inputs_produce_same_transition_outputs() {
    let first = evaluate_transition(&input()).expect("first transition");
    let second = evaluate_transition(&input()).expect("second transition");
    assert_eq!(first, second);
    assert_eq!(first.decision, DECISION_PASS);
    assert_eq!(first.outbound_envelope_refs.len(), 1);
    assert_eq!(first.effect_intent_refs.len(), 1);
    assert_eq!(first.transition_ref, molten_preserves_core::build::canonical_hash(&first.receipt_facts_value));
}

#[test]
fn missing_explicit_evidence_and_malformed_messages_deny_without_outputs() {
    let mut denied = input();
    denied.event.malformed = true;
    denied.facts.authority_refs.clear();
    denied.facts.policy_refs.clear();
    denied.facts.replay_refs.clear();
    let transition = evaluate_transition(&denied).expect("denied transition");
    assert_eq!(transition.decision, DECISION_DENY);
    assert!(transition.state_delta_ref.is_none());
    assert!(transition.outbound_envelope_refs.is_empty());
    assert!(transition.effect_intent_refs.is_empty());
    assert!(transition.diagnostics.iter().any(|diagnostic| diagnostic == "missing-explicit-authority-fact"));
    assert!(transition.diagnostics.iter().any(|diagnostic| diagnostic == "malformed-protocol-message"));
    let mut malformed_ref = input();
    malformed_ref.state.state_ref = "blake3:00".to_string();
    let error = evaluate_transition(&malformed_ref).expect_err("malformed state ref");
    assert_eq!(
        error.to_string(),
        "invalid protocol state ref blake3:00: invalid harness artifact: content ref must be blake3:<64 lowercase \
         hex chars>, got blake3:00"
    );
}

// r[verify molten.runtime_patterns.sans_io_shell_adapter]
#[test]
fn shell_drain_denies_pre_admission_mutation_and_missing_gates() {
    let transition = evaluate_transition(&input()).expect("transition");
    let drained =
        drain_shell_outputs_after_gates(&drain_input(transition, DrainFixture::UnadmittedSpeculative)).expect("drain");
    assert_eq!(drained.decision, DECISION_DENY);
    assert!(drained.diagnostics.iter().any(|diagnostic| diagnostic == "pre-admission-shell-mutation"));
    assert!(
        drained
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic == "missing-transport-admission-for-envelope")
    );
}

// r[verify molten.runtime_patterns.sans_io_replay_binding]
#[test]
fn replay_fixture_binds_transition_state_and_effect_refs() {
    let input = input();
    let transition = evaluate_transition(&input).expect("transition");
    let drained =
        drain_shell_outputs_after_gates(&drain_input(transition.clone(), DrainFixture::AdmittedClean)).expect("drain");
    assert_eq!(drained.decision, DECISION_PASS);
    let replay = replay_fixture_value(&input, &transition, &drained).expect("replay fixture");
    let fields = replay.symbol_record_fields("sans-io-replay-fixture-v1", 10).expect("replay fixture record");
    let transition_field =
        molten_preserves_core::build::record("transition", vec![molten_preserves_core::build::string(
            &transition.transition_ref,
        )]);
    assert_eq!(fields[5], transition_field);
    let drain_field = molten_preserves_core::build::record("shell-drain", vec![molten_preserves_core::build::string(
        &drained.decision_ref,
    )]);
    assert_eq!(fields[6], drain_field);
}

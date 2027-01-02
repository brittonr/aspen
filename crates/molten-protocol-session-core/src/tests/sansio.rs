//! Sans-I/O transition diagnostics depend only on the explicit state, event, and facts.

use super::support::*;
use crate::sansio::model::*;
use crate::sansio::screen::*;
use crate::sansio::*;

fn input(sequence: u64) -> Input {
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
            sequence,
            requires_authority: true,
            requires_policy: true,
            requires_replay: true,
            malformed: false,
        },
        facts: Facts {
            limit_profile_ref: content_ref('4'),
            authority_refs: vec![content_ref('5')],
            policy_refs: vec![content_ref('6')],
            replay_refs: vec![content_ref('7')],
            resource_refs: vec![content_ref('8')],
            effect_response_refs: Vec::new(),
        },
    }
}

// r[verify molten.runtime_patterns.sans_io_explicit_inputs]
// r[verify molten.fabric_transport.no_std_protocol_session_kernel]
#[test]
fn explicit_facts_pass_and_missing_facts_deny() {
    assert!(transition_diagnostics(&input(2)).is_empty());
    assert_eq!(next_phase(&input(2)), PHASE_ACTIVE);
    let mut denied = input(2);
    denied.event.malformed = true;
    denied.facts.authority_refs.clear();
    denied.facts.replay_refs.clear();
    denied.state.phase = PHASE_CLOSED.to_string();
    assert_eq!(transition_diagnostics(&denied), vec![
        "malformed-protocol-message".to_string(),
        "missing-explicit-authority-fact".to_string(),
        "missing-explicit-replay-fact".to_string(),
        "closed-protocol-transition-denied".to_string(),
    ]);
}

#[test]
fn phases_event_kinds_and_text_are_closed_vocabularies() {
    assert!(validate_phase(PHASE_INIT).is_ok());
    assert_eq!(validate_phase("paused").expect_err("phase").to_string(), "unsupported protocol phase paused");
    assert!(validate_event_kind(EVENT_CLOSE).is_ok());
    assert!(validate_event_kind("reset").is_err());
    let label = molten_preserves_core::view::FieldLabel("protocol id");
    assert!(validate_text(label, "x").is_ok());
    assert_eq!(validate_text(label, "  ").expect_err("blank").to_string(), "protocol id must not be empty");
    let mut close = input(1);
    close.event.event_kind = EVENT_CLOSE.to_string();
    assert_eq!(next_phase(&close), PHASE_CLOSED);
    assert!(transition_diagnostics(&close).is_empty());
}

// r[verify molten.runtime_patterns.sans_io_explicit_inputs]
#[hegel::test(test_cases = 64)]
fn message_sequences_pass_only_one_step_ahead(tc: hegel::TestCase) {
    let sequence = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(6));
    let diagnostics = transition_diagnostics(&input(sequence));
    let is_gap = diagnostics.iter().any(|diagnostic| diagnostic == "protocol-sequence-gap");
    let is_stale = diagnostics.iter().any(|diagnostic| diagnostic == "protocol-replay-or-stale-sequence");
    assert_eq!(is_gap, sequence > 2);
    assert_eq!(is_stale, sequence <= 1);
    assert_eq!(diagnostics.is_empty(), sequence == 2);
}

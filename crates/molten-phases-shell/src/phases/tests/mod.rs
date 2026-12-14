//! Shell lifecycle tests that render records as Preserves text, plus the facade parity tests.

mod parity;

use super::*;

fn content_ref_from_bytes(bytes: &[u8]) -> String {
    molten_preserves_shell::content_ref_from_bytes(bytes)
}

fn render(value: &molten_preserves_core::model::PackedValue) -> String {
    let value = molten_preserves_shell::iovalue_from_packed(value).expect("record iovalue");
    molten_preserves_shell::to_text(&value).expect("render record")
}

fn ready_step(actor: &str) -> molten_engine_shell::RuntimeStep {
    molten_engine_shell::RuntimeStep::Assert {
        actor: actor.to_owned(),
        value: molten_engine_shell::RuntimeValue::string("service.ready"),
    }
}

#[test]
fn failed_turn_rolls_back_pending_actions_and_records_discarded_refs() {
    let state = molten_engine_shell::RuntimeState::new(1);
    let step = ready_step("actor-1");
    let before = state.snapshot();
    let turn = state.begin_turn(&step);
    let events = state.rollback_turn(turn.clone(), step.primary_actor(), "policy denied");
    let after = state.snapshot();
    let policy_ref = content_ref_from_bytes(b"policy");
    let receipt = turn_failure_receipt(&TurnFailureInput {
        entity_kind: EntityKind::Actor,
        entity_id: "actor-1",
        failure_kind: TurnFailureKind::Denial,
        cause: "policy denied",
        before: &before,
        after_rollback: &after,
        pending_turn: &turn,
        vat_delta_refs: &[],
        one_shot_effect_refs: &[],
        policy_refs: &[policy_ref],
        evidence_refs: &[],
        logical_step: 3,
    })
    .expect("turn failure receipt");
    let rendered = render(&receipt.value);

    assert_eq!(receipt.decision, "pass");
    assert_eq!(before, after);
    assert!(matches!(events.as_slice(), [molten_engine_shell::RuntimeEvent::TurnRolledBack { .. }]));
    assert!(rendered.contains("lifecycle-turn-failure-v1"));
    assert!(rendered.contains("runtime-turn-action-assert-v1"));
}

#[test]
fn scope_cleanup_retracts_owned_assertions_subscriptions_and_messages() {
    let mut state = molten_engine_shell::RuntimeState::new(1);
    let ready = molten_engine_shell::RuntimeValue::string("service.ready");
    state.apply_step(&molten_engine_shell::RuntimeStep::Observe {
        actor: "actor-1".to_owned(),
        pattern: ready.clone(),
    });
    state.apply_step(&ready_step("actor-1"));
    state.apply_step(&molten_engine_shell::RuntimeStep::Send {
        from: "actor-1".to_owned(),
        to: "actor-2".to_owned(),
        body: ready,
    });
    let before = state.snapshot();
    let cleanup = state.cleanup_actor_scope("actor-1");
    let after = state.snapshot();
    let evidence_ref = content_ref_from_bytes(b"cleanup-evidence");
    let receipt = scope_cleanup_receipt(&ScopeCleanupInput {
        entity_kind: EntityKind::Actor,
        entity_id: "actor-1",
        cause: "stop",
        before: &before,
        after_cleanup: &after,
        cleanup: &cleanup,
        live_ref_refs: &[],
        resource_refs: &[],
        evidence_refs: &[evidence_ref],
        logical_step: 5,
    })
    .expect("cleanup receipt");

    assert_eq!(receipt.decision, "pass");
    assert_ne!(before, after);
    assert_eq!(after.assertions.len(), 0);
    assert_eq!(after.observers.len(), 0);
    assert_eq!(after.messages.len(), 0);
    assert_eq!(cleanup.assertion_refs.len(), 1);
    assert_eq!(cleanup.observer_refs.len(), 1);
    assert_eq!(cleanup.message_refs.len(), 1);
    assert!(render(&receipt.value).contains("lifecycle-scope-cleanup-v1"));
}

#[test]
fn failed_turn_discloses_one_shot_effects() {
    let state = molten_engine_shell::RuntimeState::new(1);
    let step = molten_engine_shell::RuntimeStep::Clock {
        actor: "actor-1".to_owned(),
    };
    let before = state.snapshot();
    let turn = state.begin_turn(&step);
    let after = state.snapshot();
    let effect_refs = vec![content_ref_from_bytes(b"irreversible-effect")];
    let receipt = turn_failure_receipt(&TurnFailureInput {
        entity_kind: EntityKind::Actor,
        entity_id: "actor-1",
        failure_kind: TurnFailureKind::Panic,
        cause: "panic after one-shot effect",
        before: &before,
        after_rollback: &after,
        pending_turn: &turn,
        vat_delta_refs: &[],
        one_shot_effect_refs: &effect_refs,
        policy_refs: &[],
        evidence_refs: &[],
        logical_step: 8,
    })
    .expect("turn failure receipt");
    let rendered = render(&receipt.value);

    assert_eq!(receipt.decision, "pass");
    assert!(rendered.contains("one-shot-effects"));
    assert!(rendered.contains(&effect_refs[0]));
}

#[test]
fn monitor_observes_failure_without_authority_escalation() {
    let policy_ref = content_ref_from_bytes(b"monitor-policy");
    let failure_ref = content_ref_from_bytes(b"child-failure");
    let receipt = monitor_receipt(&MonitorInput {
        observer_id: "monitor-1",
        child_id: "child-1",
        child_failure_ref: &failure_ref,
        policy_refs: &[policy_ref],
        evidence_refs: &[],
        logical_step: 9,
    })
    .expect("monitor receipt");
    let rendered = render(&receipt.value);

    assert_eq!(receipt.decision, "pass");
    assert!(rendered.contains("authority-escalated #f"));
    assert!(rendered.contains(&failure_ref));
}

#[test]
fn trace_event_binds_transition_cause_and_policy() {
    let input = TransitionInput {
        entity_kind: EntityKind::Job,
        entity_id: "job-7".to_owned(),
        from_state: State::Ready,
        to_state: State::Failed,
        action: Action::Fail,
        cause: "stage-denied".to_owned(),
        policy_refs: vec![content_ref_from_bytes(b"policy-a")],
        resource_refs: Vec::new(),
        evidence_refs: Vec::new(),
        supervisor_ref: None,
        logical_step: 9,
    };

    let event = trace_event(&input).expect("trace event");
    let rendered = render(&event.value);

    assert!(event.event_ref.starts_with("blake3:"));
    assert!(rendered.contains("lifecycle-trace-event-v1"));
    assert!(rendered.contains("stage-denied"));
}

#[test]
fn service_lifecycle_states_are_dataspace_assertions() {
    let evidence_ref = content_ref_from_bytes(b"readiness-evidence");
    let assertion = service_lifecycle_assertion("service:frontend", ServiceAssertionKind::Ready, None, &[evidence_ref])
        .expect("service assertion");
    let mut state = molten_engine_shell::RuntimeState::new(1);
    state.apply_step(&molten_engine_shell::RuntimeStep::Assert {
        actor: "service:frontend".to_owned(),
        value: assertion.clone(),
    });

    assert_eq!(state.snapshot().assertions.len(), 1);
    assert!(
        molten_preserves_shell::to_text(
            &molten_engine_shell::runtime_value_iovalue(&assertion).expect("assertion iovalue"),
        )
        .expect("render assertion")
        .contains("lifecycle-service-assertion-v1")
    );
}

#[test]
fn lifecycle_combined_denial_diagnostics_keep_order_and_receipt_refs_stable() {
    // r[verify molten.lifecycle_state_machine_proof.denial_diagnostics]
    // r[verify molten.lifecycle_state_machine_proof.denial_receipt_binding]
    let mut input = TransitionInput {
        entity_kind: EntityKind::Service,
        entity_id: "matrix-entity".to_owned(),
        from_state: State::Declared,
        to_state: State::Cleaned,
        action: Action::Start,
        cause: "matrix-proof".to_owned(),
        policy_refs: Vec::new(),
        resource_refs: Vec::new(),
        evidence_refs: Vec::new(),
        supervisor_ref: None,
        logical_step: 13,
    };
    let first = transition_receipt(&input).expect("first denial receipt");
    let second = transition_receipt(&input).expect("second denial receipt");
    let rendered = render(&first.value);

    assert_eq!(first.decision, "deny");
    assert_eq!(first.diagnostics, second.diagnostics);
    assert_eq!(first.receipt_ref, second.receipt_ref);
    assert!(rendered.contains(&first.transition_ref));
    assert!(rendered.contains("deny"));
    input.entity_id.clear();
    let error = transition_receipt(&input).expect_err("blank entity denied");
    assert_eq!(error.to_string(), "invalid harness artifact: lifecycle entity id must be non-empty");
}

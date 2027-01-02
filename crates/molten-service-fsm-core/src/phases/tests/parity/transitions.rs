//! Parity fixtures for transition records, receipts, trace events and turn-failure receipts.
//!
//! The parent module supplies the lifecycle API (kernel or shell facade), the dataspace runtime
//! types and `cref`, so the kernel and the shell run these fixtures unchanged.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The named fixture refs, appended to by every fixture group.
pub(crate) type Refs = Vec<(String, String)>;

fn input(
    entity: (EntityKind, &str),
    edge: (State, State),
    action: Action,
    cause: &str,
    logical_step: u64,
) -> TransitionInput {
    TransitionInput {
        entity_kind: entity.0,
        entity_id: entity.1.to_owned(),
        from_state: edge.0,
        to_state: edge.1,
        action,
        cause: cause.to_owned(),
        policy_refs: Vec::new(),
        resource_refs: Vec::new(),
        evidence_refs: Vec::new(),
        supervisor_ref: None,
        logical_step,
    }
}

fn matrix(edge: (State, State), action: Action) -> TransitionInput {
    input((EntityKind::Service, "matrix-entity"), edge, action, "matrix-proof", 13)
}

/// The transition inputs the parity capture named.
pub(crate) fn transition_inputs() -> Vec<(&'static str, TransitionInput)> {
    let mut spawn = input(
        (EntityKind::Actor, "actor-1"),
        (State::Declared, State::Spawning),
        Action::Spawn,
        "operator-request",
        1,
    );
    spawn.policy_refs = vec![cref(b"policy")];
    spawn.evidence_refs = vec![cref(b"evidence")];
    let jump = input((EntityKind::Service, "svc"), (State::Declared, State::Ready), Action::Ready, "bad-adapter", 2);
    let mut full = matrix((State::Ready, State::Failed), Action::Fail);
    full.policy_refs = vec![cref(b"determinism-policy")];
    full.resource_refs = vec![cref(b"determinism-resource")];
    full.evidence_refs = vec![cref(b"determinism-evidence")];
    full.supervisor_ref = Some(cref(b"determinism-supervisor"));
    let mut job = input((EntityKind::Job, "job-7"), (State::Ready, State::Failed), Action::Fail, "stage-denied", 9);
    job.policy_refs = vec![cref(b"policy-a")];
    assert_eq!(spawn.entity_kind, EntityKind::Actor);
    assert_eq!(job.entity_kind, EntityKind::Job);
    vec![
        ("spawn", spawn),
        ("jump", jump),
        ("mismatch", matrix((State::Declared, State::Spawning), Action::Start)),
        ("escape", matrix((State::Failed, State::Restarting), Action::SupervisorDecision)),
        ("combined", matrix((State::Declared, State::Cleaned), Action::Start)),
        ("full", full),
        ("job", job),
        ("vat", input((EntityKind::Vat, "vat"), (State::Stopping, State::Stopped), Action::Stop, "halt", 4)),
        (
            "session",
            input((EntityKind::Session, "s"), (State::Stopped, State::Cleaned), Action::Cleanup, "close", 5),
        ),
        (
            "handler",
            input((EntityKind::Handler, "h"), (State::Ready, State::Degraded), Action::Degrade, "slow", 6),
        ),
    ]
}

pub(crate) fn transition_refs(refs: &mut Refs) {
    for (name, transition) in transition_inputs() {
        let record = transition_record(&transition).expect("record");
        let receipt = transition_receipt(&transition).expect("receipt");
        let event = trace_event(&transition).expect("event");
        refs.push((format!("transition.{name}"), record.transition_ref));
        refs.push((format!("receipt.{name}.{}", receipt.decision), receipt.receipt_ref));
        refs.push((format!("trace.{name}"), event.event_ref));
    }
}

/// One turn failure of `actor-1` with no vat deltas or evidence.
struct TurnFailureCase<'a> {
    kind: TurnFailureKind,
    cause: &'a str,
    before: &'a RuntimeSnapshot,
    after: &'a RuntimeSnapshot,
    turn: &'a PendingTurn,
    effects: &'a [String],
    policy: &'a [String],
    logical_step: u64,
}

fn push_turn_failure(refs: &mut Refs, name: &str, failure: TurnFailureCase<'_>) {
    let receipt = turn_failure_receipt(&TurnFailureInput {
        entity_kind: EntityKind::Actor,
        entity_id: "actor-1",
        failure_kind: failure.kind,
        cause: failure.cause,
        before: failure.before,
        after_rollback: failure.after,
        pending_turn: failure.turn,
        vat_delta_refs: &[],
        one_shot_effect_refs: failure.effects,
        policy_refs: failure.policy,
        evidence_refs: &[],
        logical_step: failure.logical_step,
    })
    .expect("turn failure");
    refs.push((format!("turn-failure.{name}.{}", receipt.decision), receipt.receipt_ref));
}

fn ready_step(kind: &str) -> RuntimeStep {
    let value = RuntimeValue::string("service.ready");
    let actor = "actor-1".to_owned();
    match kind {
        "observe" => RuntimeStep::Observe { actor, pattern: value },
        "retract" => RuntimeStep::Retract { actor, value },
        "send" => RuntimeStep::Send {
            from: actor,
            to: "actor-2".to_owned(),
            body: value,
        },
        _ => RuntimeStep::Assert { actor, value },
    }
}

pub(crate) fn turn_failure_refs(refs: &mut Refs) {
    let assert = ready_step("assert");
    let state = RuntimeState::new(1);
    let before = state.snapshot();
    let turn = state.begin_turn(&assert);
    let _ = state.rollback_turn(turn.clone(), assert.primary_actor(), "policy denied");
    let after = state.snapshot();
    let policy = [cref(b"policy")];
    let rollback = TurnFailureCase {
        kind: TurnFailureKind::Denial,
        cause: "policy denied",
        before: &before,
        after: &after,
        turn: &turn,
        effects: &[],
        policy: &policy,
        logical_step: 3,
    };
    push_turn_failure(refs, "rollback", rollback);

    let mut mutated = RuntimeState::new(1);
    let mutated_before = mutated.snapshot();
    let mutated_turn = mutated.begin_turn(&assert);
    mutated.apply_step(&assert);
    let mutated_after = mutated.snapshot();
    let validation = TurnFailureCase {
        kind: TurnFailureKind::ValidationFailure,
        cause: "validation failed",
        before: &mutated_before,
        after: &mutated_after,
        turn: &mutated_turn,
        effects: &[],
        policy: &[],
        logical_step: 4,
    };
    push_turn_failure(refs, "mutated", validation);

    let clock = RuntimeStep::Clock {
        actor: "actor-1".to_owned(),
    };
    let clock_state = RuntimeState::new(1);
    let clock_before = clock_state.snapshot();
    let clock_turn = clock_state.begin_turn(&clock);
    let effects = [cref(b"irreversible-effect")];
    let panic = TurnFailureCase {
        kind: TurnFailureKind::Panic,
        cause: "panic after one-shot effect",
        before: &clock_before,
        after: &clock_before,
        turn: &clock_turn,
        effects: &effects,
        policy: &[],
        logical_step: 8,
    };
    push_turn_failure(refs, "one-shot", panic);
    assert_eq!(before.snapshot_ref(), after.snapshot_ref());
    assert_ne!(mutated_before.snapshot_ref(), mutated_after.snapshot_ref());
    staged_turn_failure_refs(refs);
}

fn staged_turn_failure_refs(refs: &mut Refs) {
    let mut staged = RuntimeState::new(1);
    staged.apply_step(&ready_step("observe"));
    staged.apply_step(&ready_step("assert"));
    let before = staged.snapshot();
    for name in ["retract", "send"] {
        let turn = staged.begin_turn(&ready_step(name));
        let failure = TurnFailureCase {
            kind: TurnFailureKind::Denial,
            cause: "staged",
            before: &before,
            after: &before,
            turn: &turn,
            effects: &[],
            policy: &[],
            logical_step: 9,
        };
        push_turn_failure(refs, name, failure);
    }
    assert!(!before.snapshot_ref().is_empty());
    assert!(!refs.is_empty());
}

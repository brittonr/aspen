//! Byte parity with the `molten` shell before extraction.
//!
//! Every ref below was computed by the shell's `IOValue` implementation of the same scenario before
//! the code moved into this kernel. A change to any canonical encoding, receipt or rendered
//! denial text that enters a value changes one of them.

mod goldens;
mod predicate_parity;

use molten_preserves_core::build::canonical_hash;
use molten_preserves_core::build::content_ref_from_bytes;
use molten_preserves_core::build::record;
use molten_preserves_core::build::string;
use molten_preserves_core::build::u64_value;

use crate::dataspace::RuntimeSnapshot;
use crate::dataspace::RuntimeState;
use crate::turn::RuntimeEvent;
use crate::turn::RuntimeStep;
use crate::value::RuntimeValue;

pub(crate) fn demo_value(text: &str) -> RuntimeValue {
    RuntimeValue::new(record("demo", vec![string(text), u64_value(7)]))
}

pub(crate) fn content(label: &str) -> String {
    content_ref_from_bytes(label.as_bytes())
}

fn steps() -> Vec<RuntimeStep> {
    vec![
        RuntimeStep::Observe {
            actor: "observer".into(),
            pattern: demo_value("a"),
        },
        RuntimeStep::Assert {
            actor: "owner".into(),
            value: demo_value("a"),
        },
        RuntimeStep::Send {
            from: "owner".into(),
            to: "observer".into(),
            body: demo_value("b"),
        },
        RuntimeStep::Clock { actor: "owner".into() },
        RuntimeStep::Random {
            actor: "owner".into(),
            upper: 10,
        },
        RuntimeStep::Retract {
            actor: "observer".into(),
            value: demo_value("a"),
        },
        RuntimeStep::Retract {
            actor: "owner".into(),
            value: demo_value("a"),
        },
    ]
}

fn assert_events(label: &str, events: &[RuntimeEvent]) {
    for (index, event) in events.iter().enumerate() {
        assert_eq!(event.event_ref(), goldens::golden(&format!("{label}.event{index}")), "{label} event {index}");
    }
}

fn run_steps(state: &mut RuntimeState) {
    for (index, step) in steps().iter().enumerate() {
        assert_eq!(step.step_ref(), goldens::golden(&format!("step{index}")));
        let (events, receipt) = state.apply_step_with_predicate_receipt(step).expect("step");
        assert_events(&format!("step{index}"), &events);
        if let Some(receipt) = receipt {
            assert_eq!(receipt.receipt_ref, goldens::golden(&format!("step{index}.receipt")));
        }
    }
}

fn run_facets(state: &mut RuntimeState) {
    let (events, receipt) = state.apply_facet_create("owner", "f1", None, Some("handler:stop")).expect("facet");
    assert_events("facet-create", &events);
    assert_eq!(receipt.receipt_ref, goldens::golden("facet-create.receipt"));
    let (events, _) = state.apply_facet_assert("owner", "f1", &demo_value("c")).expect("facet assert");
    assert_events("facet-assert", &events);
    let (events, _) = state.apply_facet_observe("owner", "f1", &demo_value("c")).expect("facet observe");
    assert_events("facet-observe", &events);
    let (events, receipt) = state.apply_facet_stop("owner", "f1").expect("facet stop");
    assert_events("facet-stop", &events);
    assert_eq!(receipt.receipt_ref, goldens::golden("facet-stop.receipt"));
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
// r[verify molten.runtime_spine.dataspace_determinism_and_rollback_integrity]
#[test]
fn turn_commit_and_rollback_keep_the_shell_event_receipt_and_snapshot_refs() {
    let mut state = RuntimeState::new(7);
    run_steps(&mut state);
    run_facets(&mut state);
    let snapshot = state.snapshot();
    assert_eq!(snapshot.snapshot_ref(), goldens::golden("snapshot"));
    let bytes = snapshot.canonical_bytes();
    assert_eq!(content_ref_from_bytes(&bytes), goldens::golden("snapshot-bytes"));
    assert_eq!(RuntimeSnapshot::from_canonical_bytes(&bytes).expect("restore"), snapshot);
    let cleanup = state.cleanup_actor_scope("observer");
    assert_eq!(cleanup.observer_refs, vec![goldens::golden("cleanup")]);
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn a_denied_step_rolls_back_with_the_shell_rendered_reason() {
    let mut exhausted = RuntimeState::new(7).snapshot();
    exhausted.effect_sequence = u64::MAX - 1;
    let mut state = RuntimeState::from_snapshot(exhausted).expect("restorable");
    let events = state.apply_step(&RuntimeStep::Clock { actor: "owner".into() });
    let [RuntimeEvent::TurnRolledBack { reason, .. }] = events.as_slice() else {
        panic!("a denied step yields exactly one rollback event: {events:?}");
    };
    assert_eq!(reason, goldens::golden("exhausted.reason"));
    assert_ne!(reason, "runtime predicate denied step: runtime effect sequence is exhausted");
    assert_eq!(events[0].event_ref(), goldens::golden("exhausted.event0"));
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn causes_demands_and_envelopes_keep_the_shell_refs() {
    let causes = [
        crate::turn::RuntimeTurnCause::PriorTurn {
            turn_ref: content("turn"),
        },
        crate::turn::RuntimeTurnCause::Cleanup,
        crate::turn::RuntimeTurnCause::LinkedTaskRelease {
            task_ref: content("task"),
            reason: crate::turn::TaskReleaseReason::Cancelled,
        },
        crate::turn::RuntimeTurnCause::PeriodicActivation { period_ticks: 5 },
        crate::turn::RuntimeTurnCause::Delay {
            causing_turn_ref: content("turn"),
            amount_ticks: 9,
        },
        crate::turn::RuntimeTurnCause::external("outside"),
    ];
    for (index, cause) in causes.iter().enumerate() {
        assert_eq!(canonical_hash(&cause.to_value()), goldens::golden(&format!("cause{index}")));
    }
    let demand = crate::dataspace::ServiceDemandAssertion {
        service_ref: content("service"),
        kind: crate::dataspace::ServiceDemandKind::ForceRun,
        demander_ref: "demander".into(),
        operation_identity: "operation:one".into(),
    };
    assert_eq!(demand.to_assertion_value().value_ref(), goldens::golden("demand"));
    let envelope = crate::envelope::Envelope::new(crate::envelope::EnvelopeInput {
        sender: crate::envelope::ActorId::parse("actor:alice").expect("sender"),
        subject: demo_value("subject"),
        body: demo_value("body"),
        blob_refs: vec![crate::envelope::ContentRef::parse(&content("blob")).expect("blob")],
        capabilities: vec![crate::envelope::Capability::parse("send:subject").expect("capability")],
        evidence_refs: vec![crate::envelope::EvidenceRef::parse(content("evidence")).expect("evidence")],
    })
    .expect("envelope");
    assert_eq!(envelope.canonical_hash(), goldens::golden("envelope"));
    let gate = crate::spine::policy_gate_receipt(&envelope, "send:other");
    assert_eq!(gate.envelope_ref, goldens::golden("envelope"));
    assert_eq!(gate.diagnostics, vec!["missing capability send:other".to_string()]);
}

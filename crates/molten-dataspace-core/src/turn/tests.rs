//! Unit tests for causal turn indexing: actor incarnation binding and cross-node causal parent
//! refs.

use molten_preserves_core::build::*;

use super::*;
use crate::dataspace::*;
use crate::datum::*;

fn sample_parent_ref(seed: u8) -> CausalParentRef {
    let mut bytes = [0_u8; 32];
    for (index, slot) in bytes.iter_mut().enumerate() {
        let offset = u8::try_from(index).unwrap_or(0);
        *slot = seed.wrapping_add(offset).max(1);
    }
    CausalParentRef::from_bytes(bytes).expect("non-zero causal parent ref")
}

// r[verify molten.runtime_spine.causal_index_and_live_capsule_capture]
#[test]
fn causal_index_round_trips_incarnation_and_cross_node_parent_ref() {
    let incarnation = ActorIncarnation::new("actor:orders/node-a", 4).expect("valid incarnation");
    let parent_ref = sample_parent_ref(0x11);
    let base = RuntimeTurnCause::PriorTurn {
        turn_ref: "blake3:1111111111111111111111111111111111111111111111111111111111111111".to_string(),
    };

    let normalized = base.clone().with_causal_index(None, None).expect("normalize empty");
    assert_eq!(normalized, base);
    assert_eq!(normalized.to_value(), base.to_value());

    let both = base.clone().with_causal_index(Some(incarnation.clone()), Some(parent_ref)).expect("bind both");
    assert_eq!(both.as_str(), "prior-turn");
    assert_eq!(both.base_cause(), &base);
    assert_eq!(both.actor_incarnation(), Some(&incarnation));
    assert_eq!(both.causal_parent_ref(), Some(parent_ref));

    let encoded = both.to_value();
    let decoded = RuntimeTurnCause::from_value(&encoded).expect("decode indexed cause");
    assert_eq!(decoded, both);

    let only_incarnation =
        RuntimeTurnCause::Cleanup.with_actor_incarnation(incarnation.clone()).expect("bind incarnation");
    assert_eq!(
        RuntimeTurnCause::from_value(&only_incarnation.to_value()).expect("decode incarnation only"),
        only_incarnation
    );

    let only_parent =
        RuntimeTurnCause::external("mesh-ingress").with_causal_parent_ref(parent_ref).expect("bind parent");
    assert_eq!(RuntimeTurnCause::from_value(&only_parent.to_value()).expect("decode parent only"), only_parent);
}

// r[verify molten.runtime_spine.causal_index_and_live_capsule_capture]
#[test]
fn turn_committed_canonical_record_binds_incarnation_and_parent_ref_deterministically() {
    let incarnation_a = ActorIncarnation::new("inc-a", 1).expect("inc-a");
    let incarnation_b = ActorIncarnation::new("inc-a", 2).expect("inc-b");
    let parent_a = sample_parent_ref(0x21);
    let parent_b = sample_parent_ref(0x42);
    let step = RuntimeStep::Assert {
        actor: "actor:worker".to_string(),
        value: RuntimeValue::string("job.accepted"),
    };

    let mut state_a = RuntimeState::new(19);
    let cause_a = RuntimeTurnCause::external("peer-stream")
        .with_causal_index(Some(incarnation_a.clone()), Some(parent_a))
        .expect("cause a");
    let (events_a, _) = state_a.apply_step_with_cause(&step, &cause_a).expect("commit a");

    let mut state_b = RuntimeState::new(19);
    let cause_b = RuntimeTurnCause::external("peer-stream")
        .with_causal_index(Some(incarnation_b), Some(parent_a))
        .expect("cause b");
    let (events_b, _) = state_b.apply_step_with_cause(&step, &cause_b).expect("commit b");

    let mut state_c = RuntimeState::new(19);
    let cause_c = RuntimeTurnCause::external("peer-stream")
        .with_causal_index(Some(incarnation_a.clone()), Some(parent_b))
        .expect("cause c");
    let (events_c, _) = state_c.apply_step_with_cause(&step, &cause_c).expect("commit c");

    let entry_a = events_a.iter().find_map(RuntimeEvent::causal_turn_entry).expect("entry a");
    let entry_b = events_b.iter().find_map(RuntimeEvent::causal_turn_entry).expect("entry b");
    let entry_c = events_c.iter().find_map(RuntimeEvent::causal_turn_entry).expect("entry c");

    assert_eq!(entry_a.actor, "actor:worker");
    assert_eq!(entry_a.cause_kind, "external");
    assert_eq!(entry_a.actor_incarnation, Some(incarnation_a));
    assert_eq!(entry_a.causal_parent_ref, Some(parent_a));
    assert!(!entry_a.event_refs.is_empty());
    assert_ne!(entry_a.turn_ref, entry_b.turn_ref, "different incarnation generation must change turn ref");
    assert_ne!(entry_a.turn_ref, entry_c.turn_ref, "different causal parent ref must change turn ref");

    let turn_event_a = events_a
        .iter()
        .find(|event| matches!(event, RuntimeEvent::TurnCommitted { .. }))
        .expect("turn committed event");
    let turn_value = turn_event_a.to_value();
    let fields = crate::packed::symbol_record_any(&turn_value, "runtime-event-turn-committed-v1")
        .expect("committed turn record");
    assert_eq!(fields.len(), 5, "indexed TurnCommitted appends incarnation and causal parent records");
    assert_eq!(
        ActorIncarnation::from_value(&fields[3]).expect("incarnation field"),
        entry_a.actor_incarnation.expect("incarnation")
    );
    assert_eq!(CausalParentRef::from_value(&fields[4]).expect("parent field"), parent_a);
}

// r[verify molten.runtime_spine.causal_index_and_live_capsule_capture]
#[test]
fn causal_parent_ref_formats_content_ref_and_w3c_traceparent() {
    let parent = sample_parent_ref(0x0a);
    let content_ref = parent.to_content_ref();
    assert!(content_ref.starts_with("blake3:"));
    assert_eq!(CausalParentRef::parse_content_ref(&content_ref).expect("parse content ref"), parent);
    assert_eq!(CausalParentRef::from_slice(parent.as_bytes()).expect("from slice"), parent);

    let sampled = parent.to_w3c_traceparent(TraceSampling::Sampled).expect("sampled traceparent");
    assert!(sampled.starts_with("00-"));
    assert!(sampled.ends_with("-01"));
    assert_eq!(sampled.len(), 55);

    let unsampled = parent.to_w3c_traceparent(TraceSampling::Unsampled).expect("unsampled traceparent");
    assert!(unsampled.ends_with("-00"));
}

// r[verify molten.runtime_spine.causal_index_and_live_capsule_capture]
#[test]
fn invalid_incarnations_parent_refs_and_malformed_indexed_causes_deny_fail_closed() {
    assert_eq!(ActorIncarnation::new("", 0), Err(RuntimeCauseIssue::EmptyActorIncarnation));
    assert_eq!(
        ActorIncarnation::new(&"x".repeat(129), 1),
        Err(RuntimeCauseIssue::ActorIncarnationTooLong { maximum: 128 })
    );
    assert!(matches!(
        ActorIncarnation::new("bad space", 1),
        Err(RuntimeCauseIssue::MalformedActorIncarnation(_))
    ));

    assert_eq!(CausalParentRef::from_bytes([0_u8; 32]), Err(RuntimeCauseIssue::ZeroCausalParentRef));
    assert_eq!(
        CausalParentRef::from_slice(&[1_u8; 31]),
        Err(RuntimeCauseIssue::InvalidCausalParentRefLength { expected: 32 })
    );
    assert!(matches!(
        CausalParentRef::parse_hex("ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef0123456789"),
        Err(RuntimeCauseIssue::MalformedCausalParentRef(_))
    ));
    assert!(matches!(
        CausalParentRef::parse_content_ref("sha256:1111111111111111111111111111111111111111111111111111111111111111"),
        Err(RuntimeCauseIssue::MalformedCausalParentRef(_))
    ));

    let mut zero_trace_id = [0_u8; 32];
    zero_trace_id[31] = 1;
    let only_tail_ref = CausalParentRef::from_bytes(zero_trace_id).expect("non-zero tail");
    assert_eq!(
        only_tail_ref.to_w3c_traceparent(TraceSampling::Sampled),
        Err(RuntimeCauseIssue::InvalidW3cTraceParent)
    );

    let empty_index = TurnCausalIndex {
        actor_incarnation: None,
        causal_parent_ref: None,
    };
    assert_eq!(
        IndexedTurnCause::new(RuntimeTurnCause::Cleanup, empty_index),
        Err(RuntimeCauseIssue::EmptyCausalIndex)
    );

    let incarnation = ActorIncarnation::new("inc-1", 1).expect("inc-1");
    let parent = sample_parent_ref(0x33);
    let indexed = RuntimeTurnCause::Cleanup.with_actor_incarnation(incarnation.clone()).expect("indexed");
    assert_eq!(
        IndexedTurnCause::new(indexed, TurnCausalIndex {
            actor_incarnation: Some(incarnation.clone()),
            causal_parent_ref: None,
        }),
        Err(RuntimeCauseIssue::NestedCausalIndex)
    );

    let out_of_order =
        record("runtime-turn-cause-v1", vec![string("cleanup"), parent.to_value(), incarnation.to_value()]);
    assert!(matches!(RuntimeTurnCause::from_value(&out_of_order), Err(RuntimeCauseIssue::MalformedCause(_))));

    let duplicate_parent =
        record("runtime-turn-cause-v1", vec![string("cleanup"), parent.to_value(), parent.to_value()]);
    assert!(matches!(RuntimeTurnCause::from_value(&duplicate_parent), Err(RuntimeCauseIssue::MalformedCause(_))));

    let unexpected_extra = record("runtime-turn-cause-v1", vec![string("cleanup"), string("rogue")]);
    assert!(matches!(RuntimeTurnCause::from_value(&unexpected_extra), Err(RuntimeCauseIssue::MalformedCause(_))));
}

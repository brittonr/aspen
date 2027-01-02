use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[test]
fn observer_notifications_coalesce_equal_assertions() {
    // r[verify molten.runtime_spine.assertion_notification_coalescing]
    let ready = RuntimeValue::string("service.ready");
    let pattern = RuntimeValue::new(RuntimePattern::exact(ready.clone()).to_value());
    let mut state = RuntimeState::new(1);
    let observed = state.apply_step(&RuntimeStep::Observe {
        actor: "observer-a".into(),
        pattern,
    });
    assert!(matches!(observed.as_slice(), [
        RuntimeEvent::ObserveRegistered { .. },
        RuntimeEvent::TurnCommitted { .. }
    ]));

    let first = state.apply_step(&RuntimeStep::Assert {
        actor: "owner-a".into(),
        value: ready.clone(),
    });
    assert!(matches!(first.as_slice(), [
        RuntimeEvent::AssertionCommitted { .. },
        RuntimeEvent::AssertionObserved { .. },
        RuntimeEvent::TurnCommitted { .. }
    ]));

    let duplicate_owner = state.apply_step(&RuntimeStep::Assert {
        actor: "owner-b".into(),
        value: ready.clone(),
    });
    assert!(matches!(duplicate_owner.as_slice(), [
        RuntimeEvent::AssertionCommitted { .. },
        RuntimeEvent::TurnCommitted { .. }
    ]));

    let duplicate_owner_again = state.apply_step(&RuntimeStep::Assert {
        actor: "owner-b".into(),
        value: ready,
    });
    assert!(matches!(duplicate_owner_again.as_slice(), [
        RuntimeEvent::AssertionCommitted { .. },
        RuntimeEvent::TurnCommitted { .. }
    ]));
}

#[test]
fn retraction_notifies_only_after_the_last_owner_withdraws() {
    // r[verify molten.runtime_spine.assertion_notification_coalescing]
    let ready = RuntimeValue::string("service.ready");
    let pattern = RuntimeValue::new(RuntimePattern::exact(ready.clone()).to_value());
    let mut state = RuntimeState::new(1);
    state.apply_step(&RuntimeStep::Observe {
        actor: "observer-a".into(),
        pattern,
    });
    state.apply_step(&RuntimeStep::Assert {
        actor: "owner-a".into(),
        value: ready.clone(),
    });
    state.apply_step(&RuntimeStep::Assert {
        actor: "owner-b".into(),
        value: ready.clone(),
    });

    let first = state.apply_step(&RuntimeStep::Retract {
        actor: "owner-a".into(),
        value: ready.clone(),
    });
    assert!(matches!(first.as_slice(), [
        RuntimeEvent::AssertionRetracted { .. },
        RuntimeEvent::TurnCommitted { .. }
    ]));
    assert_eq!(state.snapshot().assertions.len(), 1);
    assert!(state.snapshot().assertions.iter().any(|assertion| assertion.actor == "owner-b"));

    let last = state.apply_step(&RuntimeStep::Retract {
        actor: "owner-b".into(),
        value: ready,
    });
    assert!(matches!(last.as_slice(), [
        RuntimeEvent::AssertionRetracted { .. },
        RuntimeEvent::AssertionRetractionObserved { .. },
        RuntimeEvent::TurnCommitted { .. }
    ]));
    assert!(state.snapshot().assertions.is_empty());
}

#[test]
fn distinct_assertion_values_notify_separately() {
    // r[verify molten.runtime_spine.assertion_notification_coalescing]
    let pattern = RuntimeValue::new(RuntimePattern::wildcard("subject").to_value());
    let mut state = RuntimeState::new(1);
    state.apply_step(&RuntimeStep::Observe {
        actor: "observer-a".into(),
        pattern,
    });

    for value in ["service.ready", "service.ready.extra"] {
        let events = state.apply_step(&RuntimeStep::Assert {
            actor: "owner-a".into(),
            value: RuntimeValue::string(value),
        });
        assert!(matches!(events.as_slice(), [
            RuntimeEvent::AssertionCommitted { .. },
            RuntimeEvent::AssertionObserved { .. },
            RuntimeEvent::TurnCommitted { .. }
        ]));
    }
}

#[test]
fn owner_scope_cleanup_keeps_a_value_visible_while_another_owner_remains() {
    // r[verify molten.runtime_spine.assertion_notification_coalescing]
    let ready = RuntimeValue::string("service.ready");
    let pattern = RuntimeValue::new(RuntimePattern::exact(ready.clone()).to_value());
    let mut state = RuntimeState::new(1);
    state.apply_step(&RuntimeStep::Observe {
        actor: "observer-a".into(),
        pattern,
    });
    state.apply_step(&RuntimeStep::Assert {
        actor: "owner-a".into(),
        value: ready.clone(),
    });
    state.apply_step(&RuntimeStep::Assert {
        actor: "owner-b".into(),
        value: ready,
    });

    state.cleanup_actor_scope("owner-a");
    assert_eq!(state.snapshot().assertions.len(), 1);
    assert!(state.snapshot().assertions.iter().any(|assertion| assertion.actor == "owner-b"));

    state.cleanup_actor_scope("owner-b");
    assert!(state.snapshot().assertions.is_empty());
}

#[test]
fn retracting_an_unheld_assertion_rolls_back_before_commit() {
    // r[verify molten.runtime_spine.assertion_notification_coalescing]
    let ready = RuntimeValue::string("service.ready");
    let mut state = RuntimeState::new(1);
    let before = state.snapshot();

    let events = state.apply_step(&RuntimeStep::Retract {
        actor: "owner-a".into(),
        value: ready,
    });

    assert!(matches!(events.as_slice(), [RuntimeEvent::TurnRolledBack { reason, .. }]
        if reason == "runtime retraction requires a committed assertion"));
    assert_eq!(state.snapshot(), before);
}

fn actor1_facet(facet_id: &str) -> FacetTarget<'_> {
    FacetTarget {
        actor: "actor-1",
        facet_id,
    }
}

fn create_parent_and_child(state: &mut RuntimeState) {
    state
        .apply_facet_create(FacetCreate {
            actor: "actor-1",
            facet_id: "facet:parent",
            parent: None,
            stop_handler_ref: Some("handler:parent"),
        })
        .expect("create parent facet");
    state
        .apply_facet_create(FacetCreate {
            actor: "actor-1",
            facet_id: "facet:child",
            parent: Some("facet:parent"),
            stop_handler_ref: Some("handler:child"),
        })
        .expect("create child facet");
}

#[test]
fn facet_stop_orders_children_before_parent_and_runs_handlers_last() {
    // r[verify molten.runtime_spine.facet_owner_scopes]
    let parent_value = RuntimeValue::string("parent.ready");
    let child_value = RuntimeValue::string("child.ready");
    let mut state = RuntimeState::new(1);
    create_parent_and_child(&mut state);
    let (parent, child) = (actor1_facet("facet:parent"), actor1_facet("facet:child"));
    state.apply_facet_assert(parent, &parent_value).expect("assert parent state");
    state.apply_facet_assert(child, &child_value).expect("assert child state");

    let (events, receipt) = state.apply_facet_stop(parent).expect("stop parent facet");

    assert_eq!(receipt.decision, PredicateDecision::Pass);
    let (facet_events, turn_record) = events.split_at(6);
    assert_eq!(facet_events, vec![
        RuntimeEvent::AssertionRetracted {
            actor: "actor-1".to_string(),
            value: child_value,
        },
        RuntimeEvent::FacetStopped {
            facet_id: "facet:child".to_string(),
        },
        RuntimeEvent::FacetStopHandlerRan {
            facet_id: "facet:child".to_string(),
            handler_ref: "handler:child".to_string(),
        },
        RuntimeEvent::AssertionRetracted {
            actor: "actor-1".to_string(),
            value: parent_value,
        },
        RuntimeEvent::FacetStopped {
            facet_id: "facet:parent".to_string(),
        },
        RuntimeEvent::FacetStopHandlerRan {
            facet_id: "facet:parent".to_string(),
            handler_ref: "handler:parent".to_string(),
        },
    ]);
    assert!(matches!(turn_record, [RuntimeEvent::TurnCommitted { .. }]));
    let snapshot = state.snapshot();
    assert!(snapshot.assertions.is_empty());
    assert_eq!(
        snapshot.facets.get("facet:parent").map(|facet| facet.state),
        Some(crate::journal::RuntimeFacetState::Stopped)
    );
    assert_eq!(
        snapshot.facets.get("facet:child").map(|facet| facet.state),
        Some(crate::journal::RuntimeFacetState::Stopped)
    );
}

#[test]
fn stopped_facet_denies_late_assertions_observers_and_children() {
    // r[verify molten.runtime_spine.facet_owner_scopes]
    let value = RuntimeValue::string("service.ready");
    let pattern = RuntimeValue::new(RuntimePattern::exact(value.clone()).to_value());
    let mut state = RuntimeState::new(1);
    let parent = FacetTarget {
        actor: "actor-1",
        facet_id: "facet:parent",
    };
    state
        .apply_facet_create(FacetCreate {
            actor: "actor-1",
            facet_id: "facet:parent",
            parent: None,
            stop_handler_ref: None,
        })
        .expect("create parent facet");
    state.apply_facet_stop(parent).expect("stop parent facet");

    assert!(state.apply_facet_assert(parent, &value).is_err());
    assert!(state.apply_facet_observe(parent, &pattern).is_err());
    assert!(
        state
            .apply_facet_create(FacetCreate {
                actor: "actor-1",
                facet_id: "facet:child",
                parent: Some("facet:parent"),
                stop_handler_ref: None,
            })
            .is_err()
    );
    assert!(state.apply_facet_stop(parent).is_err());
    assert_eq!(
        state.snapshot().facets.get("facet:parent").map(|facet| facet.state),
        Some(crate::journal::RuntimeFacetState::Stopped)
    );
}

#[test]
fn crash_cleanup_removes_facet_state_without_running_handlers() {
    // r[verify molten.runtime_spine.facet_owner_scopes]
    let parent_value = RuntimeValue::string("parent.ready");
    let child_value = RuntimeValue::string("child.ready");
    let pattern = RuntimeValue::new(RuntimePattern::wildcard("subject").to_value());
    let mut state = RuntimeState::new(1);
    create_parent_and_child(&mut state);
    let (parent, child) = (actor1_facet("facet:parent"), actor1_facet("facet:child"));
    state.apply_facet_assert(parent, &parent_value).expect("assert parent state");
    state.apply_facet_assert(child, &child_value).expect("assert child state");
    state.apply_facet_observe(child, &pattern).expect("observe in child facet");

    let cleanup = state.cleanup_actor_scope("actor-1");

    assert_eq!(cleanup.actor, "actor-1");
    assert_eq!(cleanup.assertion_refs.len(), 2);
    assert_eq!(cleanup.observer_refs.len(), 1);
    let snapshot = state.snapshot();
    assert!(snapshot.assertions.is_empty());
    assert!(snapshot.observers.is_empty());
    assert!(snapshot.facets.is_empty());
}

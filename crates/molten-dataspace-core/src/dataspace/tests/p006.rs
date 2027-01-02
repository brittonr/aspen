use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

// Bounded Hegel properties for recorded clock and random responses and for force-run demand
// precedence. They reuse the fixtures of the determinism regressions in `p005`.

pub(super) const PROPERTY_MAX_BOUNDARY_OFFSET: u64 = 3;
pub(super) const PROPERTY_MAX_RANDOM_UPPER: u64 = 1_000;
pub(super) const PROPERTY_MAX_DEMANDS: usize = 6;

/// A recorded clock value near the current time or near the restorable maximum, where regression
/// and exhaustion live.
pub(super) fn draw_recorded_clock_value(tc: &hegel::TestCase, logical_time: u64) -> u64 {
    let delta = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(PROPERTY_MAX_BOUNDARY_OFFSET));
    match tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(2)) {
        0 => logical_time.saturating_sub(delta),
        1 => logical_time.saturating_add(delta),
        _ => u64::MAX - delta,
    }
}

#[hegel::test(test_cases = 64)]
fn hegel_recorded_clock_responses_never_regress_or_exhaust_logical_time(tc: hegel::TestCase) {
    // r[verify molten.runtime_spine.dataspace_determinism_and_rollback_integrity]
    let is_near_maximum = tc.draw(hegel::generators::booleans());
    let logical_time = if is_near_maximum {
        u64::MAX
            - 2
            - tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(PROPERTY_MAX_BOUNDARY_OFFSET))
    } else {
        tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(1_000_000))
    };
    let recorded = draw_recorded_clock_value(&tc, logical_time);
    let mut state = determinism_state_with_counters(DeterminismCounters {
        logical_time,
        effect_sequence: 0,
    });
    let request = state
        .begin_effect_for_step(&RuntimeStep::Clock {
            actor: "clock-actor".into(),
        })
        .expect("checked sequence")
        .expect("clock request");
    let before = state.snapshot();

    let replayed = recorded_effect_response_transition(&before, &request, recorded);
    let is_admissible = recorded >= logical_time && recorded <= u64::MAX - 2;
    assert_eq!(replayed.is_ok(), is_admissible, "recorded {recorded} at logical time {logical_time}");
    if let Ok(replayed) = replayed {
        assert_eq!(replayed.after.logical_time, recorded + 1);
        RuntimeState::from_snapshot(replayed.after).expect("an admitted replay stays restorable");
    }
}

#[hegel::test(test_cases = 64)]
fn hegel_recorded_random_values_replay_only_inside_their_range(tc: hegel::TestCase) {
    // r[verify molten.runtime_spine.dataspace_determinism_and_rollback_integrity]
    let upper = tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(PROPERTY_MAX_RANDOM_UPPER));
    let delta = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(PROPERTY_MAX_BOUNDARY_OFFSET));
    let recorded = if tc.draw(hegel::generators::booleans()) {
        upper.saturating_sub(delta + 1)
    } else {
        upper + delta
    };
    let mut state = RuntimeState::new(DETERMINISM_SEED);
    let request = state
        .begin_effect_for_step(&RuntimeStep::Random {
            actor: "random-actor".into(),
            upper,
        })
        .expect("checked sequence")
        .expect("random request");
    let before = state.snapshot();

    let replayed = recorded_effect_response_transition(&before, &request, recorded);
    assert_eq!(replayed.is_ok(), recorded < upper, "recorded {recorded} for range 0..{upper}");
}

pub(super) fn property_demand(kind: ServiceDemandKind, index: usize) -> RuntimeAssertion {
    RuntimeAssertion {
        actor: DETERMINISM_DEMANDER_REF.to_string(),
        value: ServiceDemandAssertion {
            service_ref: DETERMINISM_SERVICE_REF.to_string(),
            kind,
            demander_ref: DETERMINISM_DEMANDER_REF.to_string(),
            operation_identity: format!("operation:property-{index}"),
        }
        .to_assertion_value(),
        facet: None,
    }
}

#[hegel::test(test_cases = 64)]
fn hegel_force_run_outranks_dependency_gated_in_every_order(tc: hegel::TestCase) {
    // r[verify molten.runtime_spine.dataspace_determinism_and_rollback_integrity]
    let demand_count = tc.draw(hegel::generators::integers::<usize>().min_value(1).max_value(PROPERTY_MAX_DEMANDS));
    let mut assertions = Vec::with_capacity(demand_count);
    let mut has_force_run = false;
    for index in 0..demand_count {
        let is_force_run = tc.draw(hegel::generators::booleans());
        has_force_run |= is_force_run;
        let kind = if is_force_run {
            ServiceDemandKind::ForceRun
        } else {
            ServiceDemandKind::DependencyGated
        };
        assertions.push(property_demand(kind, index));
    }

    let demands = ServiceDemandSet::derive(&assertions).expect("demand set");
    let expected = if has_force_run {
        vec![DETERMINISM_SERVICE_REF.to_string()]
    } else {
        Vec::new()
    };
    assert_eq!(demands.force_run_service_refs(), expected);
}

#[test]
fn facet_stop_notifies_observers_when_the_last_owner_retracts() {
    // r[verify molten.runtime_spine.dataspace_determinism_and_rollback_integrity]
    let ready = determinism_ready_value();
    let pattern = determinism_exact_pattern(&ready);
    let mut state = RuntimeState::new(DETERMINISM_SEED);
    let parent = FacetTarget {
        actor: "actor-1",
        facet_id: "facet:parent",
    };
    let child = FacetTarget {
        actor: "actor-1",
        facet_id: "facet:child",
    };
    let root = FacetTarget {
        actor: "actor-1",
        facet_id: "facet:root",
    };
    state.apply_step(&RuntimeStep::Observe {
        actor: "watcher".into(),
        pattern: pattern.clone(),
    });
    state
        .apply_facet_create(FacetCreate {
            actor: "actor-1",
            facet_id: "facet:parent",
            parent: None,
            stop_handler_ref: None,
        })
        .expect("parent");
    state
        .apply_facet_create(FacetCreate {
            actor: "actor-1",
            facet_id: "facet:child",
            parent: Some("facet:parent"),
            stop_handler_ref: None,
        })
        .expect("child");
    state.apply_facet_observe(child, &pattern).expect("stopping observer");
    state.apply_facet_assert(parent, &ready).expect("parent assertion");
    state.apply_facet_assert(child, &ready).expect("child assertion");

    let (events, _) = state.apply_facet_stop(parent).expect("stop");
    assert_eq!(determinism_retraction_notices(&events), vec![&RuntimeEvent::AssertionRetractionObserved {
        observer: "watcher".to_string(),
        owner: "actor-1".to_string(),
        value: ready.clone(),
    }]);
    assert!(state.snapshot().assertions.is_empty());

    let mut shared = RuntimeState::new(DETERMINISM_SEED);
    shared.apply_step(&RuntimeStep::Observe {
        actor: "watcher".into(),
        pattern,
    });
    shared.apply_step(&RuntimeStep::Assert {
        actor: "other-owner".into(),
        value: ready.clone(),
    });
    shared
        .apply_facet_create(FacetCreate {
            actor: "actor-1",
            facet_id: "facet:root",
            parent: None,
            stop_handler_ref: None,
        })
        .expect("facet");
    shared.apply_facet_assert(root, &ready).expect("facet assertion");
    let (shared_events, _) = shared.apply_facet_stop(root).expect("stop");
    assert!(determinism_retraction_notices(&shared_events).is_empty(), "another owner keeps the value visible");
}

#[test]
fn force_run_demand_outranks_dependency_gated_in_any_order() {
    // r[verify molten.runtime_spine.dataspace_determinism_and_rollback_integrity]
    let demand_assertion = |kind: ServiceDemandKind, operation: &str| RuntimeAssertion {
        actor: DETERMINISM_DEMANDER_REF.to_string(),
        value: ServiceDemandAssertion {
            service_ref: DETERMINISM_SERVICE_REF.to_string(),
            kind,
            demander_ref: DETERMINISM_DEMANDER_REF.to_string(),
            operation_identity: operation.to_string(),
        }
        .to_assertion_value(),
        facet: None,
    };
    let gated = demand_assertion(ServiceDemandKind::DependencyGated, "operation:gated");
    let forced = demand_assertion(ServiceDemandKind::ForceRun, "operation:forced");
    for assertions in [[gated.clone(), forced.clone()], [forced.clone(), gated.clone()]] {
        let demands = ServiceDemandSet::derive(&assertions).expect("demand set");
        assert_eq!(demands.force_run_service_refs(), vec![DETERMINISM_SERVICE_REF.to_string()]);
        assert_eq!(demands.live_demand_count(DETERMINISM_SERVICE_REF), 1);
    }

    let mut state = RuntimeState::new(DETERMINISM_SEED);
    for assertion in [&gated, &forced] {
        state.apply_step(&RuntimeStep::Assert {
            actor: assertion.actor.clone(),
            value: assertion.value.clone(),
        });
    }
    let live = state.live_assertions().iter().cloned().collect::<Vec<_>>();
    let demands = ServiceDemandSet::derive(&live).expect("live demand set");
    assert_eq!(demands.force_run_service_refs(), vec![DETERMINISM_SERVICE_REF.to_string()]);

    let gated_only = ServiceDemandSet::derive(std::slice::from_ref(&gated)).expect("gated demand set");
    assert!(gated_only.force_run_service_refs().is_empty());
    assert_eq!(gated_only.demanded_service_refs(), vec![DETERMINISM_SERVICE_REF.to_string()]);
}

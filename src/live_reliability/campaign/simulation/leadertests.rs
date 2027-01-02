//! Readiness only on an agreed, known leader: the dry-run cohort reports no leader through an
//! election, and the driver's stabilize gate counts only rounds in which every endpoint names the
//! same cohort member as leader in the same term, over at least one maximal election.

type Mechanism = crate::live_reliability::fault::Mechanism;
/// One endpoint's probe answer: its term and observed leader.
type View = Option<(u64, Option<String>)>;

fn restart_of_leader() -> super::super::config::Admitted {
    let fault = super::super::admission::testsupport::fault(
        Mechanism::ProcessRestart {
            endpoint: super::super::admission::testsupport::endpoints()[0].clone(),
            down_ms: 500,
            snapshot_catch_up: false,
        },
        10_000,
    );
    super::super::admission::testsupport::admitted(super::super::execution::drivertests::workload(fault))
}

/// Every endpoint's probe view and the driver's agreement over `cohort`.
fn views(
    admitted: &super::super::config::Admitted,
    cohort: &super::super::simulated::Cohort,
) -> (Vec<View>, Option<super::super::verify::Agreed>) {
    let checker = super::super::admission::testsupport::ValidChecker;
    let ports = super::super::ports::Bindings {
        remote: cohort,
        client: cohort,
        clock: cohort,
        checker: &checker,
    };
    let session = super::super::effects::Session::new(admitted, ports);
    let hosts = &admitted.config.hosts;
    let views = hosts.iter().map(|host| super::super::workload::probe_view(&session, &host.endpoint)).collect();
    (views, super::super::verify::agreement(&session))
}

fn lifecycle_times(history: &serde_json::Value, phase: &str) -> Vec<u64> {
    let events = history["events"].as_array().expect("events");
    events
        .iter()
        .filter(|event| event["kind"] == "lifecycle" && event["phase"] == phase)
        .filter_map(|event| event["controller_time_ns"].as_u64())
        .collect()
}

// r[verify molten.testing.live_cohort_leader_stability]
#[test]
fn an_agreed_term_without_a_known_leader_never_becomes_ready() {
    let admitted = restart_of_leader();
    let leader = super::super::admission::testsupport::node("172.16.0.10");
    let cohort = super::super::simulated::Cohort::new(
        &admitted.config,
        Some(super::super::admission::testsupport::readiness_hook()),
    )
    .with_election_ms(3_600_000);
    let (before, agreed) = views(&admitted, &cohort);
    assert_eq!(agreed.map(|agreed| agreed.leader), Some(leader), "{before:?}");
    let (outcome, _) = super::super::execution::drivertests::drive_with(&admitted, &cohort, &cohort);
    let outcome = outcome.expect("driver completes");
    assert!(outcome.issues.contains(&"recovery-not-ready".to_owned()), "{:?}", outcome.issues);
    let (after, agreed) = views(&admitted, &cohort);
    let term = after[0].as_ref().map(|(term, _)| *term);
    assert!(term.is_some(), "{after:?}");
    // Every member reports the same term; the restarted leader observes no leader, while the
    // followers still name the lost one: no common known leader, so no agreement.
    assert!(after.iter().all(|view| view.as_ref().is_some_and(|(t, _)| Some(*t) == term)), "{after:?}");
    assert_eq!(after[0].as_ref().and_then(|(_, leader)| leader.clone()), None, "{after:?}");
    assert_eq!(agreed, None, "an agreed term without a known common leader is no agreement");
    let history: serde_json::Value = serde_json::from_slice(&outcome.campaign.history).expect("history");
    assert!(lifecycle_times(&history, "ready").is_empty());
    assert!(lifecycle_times(&history, "stable-membership").is_empty());
    assert!(super::super::execution::drivertests::import(&admitted, &outcome).is_err());
}

fn agreed(term: u64, leader: &str) -> super::super::verify::Agreed {
    super::super::verify::Agreed {
        term,
        leader: leader.into(),
    }
}

// r[verify molten.testing.live_cohort_leader_stability]
#[test]
fn a_leader_or_term_change_restarts_the_count() {
    let first = super::super::verify::Streak::extend(None, agreed(2, "node-a"), 10);
    let held = super::super::verify::Streak::extend(Some(first), agreed(2, "node-a"), 20);
    assert_eq!((held.count, held.since_ns), (2, 10));
    let moved = super::super::verify::Streak::extend(Some(held.clone()), agreed(2, "node-b"), 30);
    assert_eq!((moved.count, moved.since_ns), (1, 30));
    let reelected = super::super::verify::Streak::extend(Some(held), agreed(3, "node-a"), 30);
    assert_eq!((reelected.count, reelected.since_ns), (1, 30));
    assert!(
        !reelected.is_ready(super::super::verify::ReadinessThreshold {
            observations: 1,
            window_ns: 5,
            at_ns: 34
        }),
        "a restarted count needs the whole window again"
    );
    assert!(reelected.is_ready(super::super::verify::ReadinessThreshold {
        observations: 1,
        window_ns: 5,
        at_ns: 35
    }));
}

// r[verify molten.testing.live_cohort_leader_stability]
#[test]
fn an_agreed_leader_held_for_the_whole_window_becomes_ready() {
    let window_ms = super::super::verify::ELECTION_WINDOW_MS;
    let mut streak = super::super::verify::Streak::extend(None, agreed(4, "node-c"), 0);
    let ns_per_ms = super::super::effects::NS_PER_MS;
    for at_ms in [1_000, 2_000, 3_000] {
        streak = super::super::verify::Streak::extend(Some(streak), agreed(4, "node-c"), at_ms * ns_per_ms);
        assert!(
            !streak.is_ready(super::super::verify::ReadinessThreshold {
                observations: 3,
                window_ns: window_ms * ns_per_ms,
                at_ns: at_ms * ns_per_ms,
            }),
            "{at_ms} ms"
        );
    }
    assert!(streak.is_ready(super::super::verify::ReadinessThreshold {
        observations: 3,
        window_ns: window_ms * ns_per_ms,
        at_ns: window_ms * ns_per_ms,
    }));
    let fault = |stable_membership_ms| crate::live_reliability::fault::Profile {
        stable_membership_ms,
        ..super::super::admission::testsupport::fault(Mechanism::NoFault, 10_000)
    };
    assert_eq!(super::super::verify::stable_window_ms(&fault(100)), window_ms);
    assert_eq!(super::super::verify::stable_window_ms(&fault(9_000)), 9_000);
    // A leader killed by the fault: ready waits for the election and then one whole window.
    let admitted = restart_of_leader();
    let (outcome, _) = super::super::execution::drivertests::drive(
        &admitted,
        Some(super::super::admission::testsupport::readiness_hook()),
    );
    let outcome = outcome.expect("driver completes");
    assert_eq!(outcome.issues, Vec::<String>::new());
    let history: serde_json::Value = serde_json::from_slice(&outcome.campaign.history).expect("history");
    let (applied, recovered) = (lifecycle_times(&history, "fault")[0], lifecycle_times(&history, "recovery")[0]);
    let samples = lifecycle_times(&history, "stable-membership");
    let [ready] = lifecycle_times(&history, "ready")[..] else {
        panic!("one ready event")
    };
    assert!(samples.iter().all(|at| *at > recovered && *at <= ready), "{samples:?}");
    assert!(
        samples[0] - applied >= super::super::simulated::ELECTION_MS * ns_per_ms,
        "no leader before the election"
    );
    assert!(ready - samples[0] >= window_ms * ns_per_ms, "{samples:?} {ready}");
}

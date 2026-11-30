//! The fast-path operator status readback; the enable and disable workflows are in `actions`.

mod actions;

type Snapshot = crate::fabric_consistency::fastpath::shell::FastPathStatusSnapshot;
type Selection = molten_fastpath_core::envelope::SelectionMode;
type Admission = molten_fastpath_core::acceleration::ledger::AdmissionOutcome;
type Availability = molten_fastpath_core::acceleration::compose::PathAvailability;
type Route = molten_fastpath_core::acceleration::helm::RouteDecision;

const RESOURCE_BOUND: u32 = 4;

fn test_ref(label: &str) -> String {
    crate::preserves_rail::canonical_hash(&crate::preserves_rail::record(
        "fabric-consistency-fastpath-operator-test",
        vec![crate::preserves_rail::string(label)],
    ))
    .expect("fast-path operator test ref")
}

fn denial_ref() -> String {
    crate::fabric_consistency::raft::production_admission_decision()
        .expect("production denial")
        .receipt_ref
}

fn route() -> Route {
    Route {
        choice: molten_fastpath_core::acceleration::helm::RouteChoice::OriginalOnly,
        reason: molten_fastpath_core::acceleration::helm::RouteReason::FastPathUnavailable,
    }
}

/// A shell snapshot: an active node with one replica lost, or a service that never started a node.
fn snapshot(selection: Selection, admission: Admission, is_active: bool) -> Snapshot {
    Snapshot {
        node_id: "node-0".to_owned(),
        is_active,
        inactive_reason: (!is_active)
            .then_some(crate::fabric_consistency::fastpath::shell::InactiveReason::NotAdmitted),
        admission,
        issues: Vec::new(),
        selection,
        base_term: 3,
        acceleration_view: if is_active { 3 } else { 0 },
        is_leading: is_active,
        recovery_phase: is_active.then_some(molten_fastpath_core::succession::RecoveryPhase::Normal),
        availability: is_active.then_some(Availability {
            base_available: true,
            fast_available: false,
        }),
        is_every_replica_required: is_active,
        resources: molten_fastpath_core::acceleration::blueprint::ResourceEnvelope {
            max_inflight_fast_attempts: RESOURCE_BOUND,
            max_recovery_set: RESOURCE_BOUND,
            max_fanout_per_attempt: RESOURCE_BOUND,
        },
        inflight_attempts: usize::from(is_active),
        peak_inflight_attempts: if is_active { 2 } else { 0 },
        counters: crate::fabric_consistency::fastpath::shell::NodeCounters {
            fast_commits: 5,
            ..Default::default()
        },
        send_failures: 1,
        fault: None,
        is_order_promise_broken: false,
        route: is_active.then(route),
        evidence_ref: test_ref("ledger"),
        evidence_records: 7,
        is_production_admitted: false,
        non_claims: molten_fastpath_core::acceleration::blueprint::required_non_claims()
            .iter()
            .map(|claim| (*claim).to_owned())
            .collect(),
    }
}

fn status(selection: Selection, admission: Admission, is_active: bool) -> super::FastPathStatus {
    let snapshot = snapshot(selection, admission, is_active);
    super::fast_path_status(&snapshot, &denial_ref()).expect("fast-path status")
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
// r[verify molten.consensus.fast_path_acceleration.nonclaims]
#[test]
fn status_readback_shows_each_field() {
    let active = status(Selection::ExperimentalLoopbackHarness, Admission::Admitted, true);
    assert_eq!(active.node_id, "node-0");
    assert_eq!(active.selection, Selection::ExperimentalLoopbackHarness);
    assert_eq!(active.admission, Admission::Admitted);
    assert!(active.issues.is_empty());
    assert!(active.is_active);
    assert_eq!(active.inactive_reason, None);
    assert_eq!((active.base_term, active.acceleration_view), (3, 3));
    assert!(active.is_leading);
    assert_eq!(active.base_health, super::PathHealth::Available);
    assert_eq!(active.fast_health, super::PathHealth::Unavailable);
    assert_eq!(
        active.path_availability,
        Some(Availability {
            base_available: true,
            fast_available: false,
        })
    );
    assert!(active.is_every_replica_required);
    assert_eq!(active.route, Some(route()));
    assert_eq!(active.recovery_phase, Some(molten_fastpath_core::succession::RecoveryPhase::Normal));
    assert_eq!(active.resources.envelope.max_inflight_fast_attempts, RESOURCE_BOUND);
    assert_eq!((active.resources.inflight_attempts, active.resources.peak_inflight_attempts), (1, 2));
    assert_eq!(active.resources.send_failures, 1);
    assert_eq!(active.counters.fast_commits, 5);
    assert_eq!(active.fault, None);
    assert!(!active.is_order_promise_broken);
    assert_eq!((active.evidence_ref.as_str(), active.evidence_records), (test_ref("ledger").as_str(), 7));
    assert!(!active.production_admitted);
    assert_eq!(active.production_admission_ref, denial_ref());
    assert!(active.non_claims.iter().any(|claim| claim == "no-production-admission"));
    super::verify_fast_path_status(&active).expect("bound denial");

    let inactive = status(Selection::Live, Admission::Denied, false);
    assert_eq!(inactive.base_health, super::PathHealth::Unobserved);
    assert_eq!(inactive.fast_health, super::PathHealth::Unavailable);
    assert_eq!((inactive.path_availability, inactive.route, inactive.recovery_phase), (None, None, None));
    assert!(!inactive.is_every_replica_required);
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
#[test]
fn fast_health_separates_faults_from_availability() {
    let harness = || snapshot(Selection::ExperimentalLoopbackHarness, Admission::Admitted, true);
    let health = |snapshot: &Snapshot| super::fast_path_status(snapshot, &denial_ref()).expect("status").fast_health;
    let mut available = harness();
    available.availability = Some(Availability {
        base_available: true,
        fast_available: true,
    });
    assert_eq!(health(&available), super::PathHealth::Available);
    let mut faulted = available.clone();
    faulted.fault = Some(crate::fabric_consistency::fastpath::shell::NodeFault::TrackingBound);
    assert_eq!(health(&faulted), super::PathHealth::Faulted);
    let mut broken = available;
    broken.is_order_promise_broken = true;
    assert_eq!(health(&broken), super::PathHealth::Faulted);
}

// r[verify molten.consensus.fast_path_acceleration.nonclaims]
// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn status_refuses_production_claims_and_substituted_receipts() {
    let good = snapshot(Selection::ExperimentalLoopbackHarness, Admission::Admitted, true);
    let refuse = |snapshot: &Snapshot, receipt: &str| {
        super::fast_path_status(snapshot, receipt).expect_err("refused status").to_string()
    };
    assert!(refuse(&good, &test_ref("substituted-receipt")).contains("production denial"));
    let mut admitted = good.clone();
    admitted.is_production_admitted = true;
    assert!(refuse(&admitted, &denial_ref()).contains("production denial"));
    let mut overclaimed = good.clone();
    overclaimed.non_claims.remove("no-production-admission");
    assert!(refuse(&overclaimed, &denial_ref()).contains("non-claim"));
    let mut inactive = snapshot(Selection::Production, Admission::Denied, false);
    super::fast_path_status(&inactive, &denial_ref()).expect("an inactive status without a route");
    inactive.route = Some(route());
    assert!(refuse(&inactive, &denial_ref()).contains("routing decision"));
    let mut unbound = good;
    unbound.evidence_ref = "ledger".to_owned();
    refuse(&unbound, &denial_ref());

    let bound = status(Selection::ExperimentalLoopbackHarness, Admission::Admitted, true);
    let mut substituted = bound.clone();
    substituted.production_admission_ref = test_ref("substituted-receipt");
    super::verify_fast_path_status(&substituted).expect_err("substituted receipt");
    let mut promoted = bound;
    promoted.production_admitted = true;
    super::verify_fast_path_status(&promoted).expect_err("production claim");
}

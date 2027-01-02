//! Single-member disk loss over the dry-run guest cohort: its admission, the wipe it plans, and
//! the effect record and import of runs whose wipe and rebuild were, or were not, observed.

type Mechanism = crate::live_reliability::fault::Mechanism;
type RebuildStatus = crate::live_reliability::protocol::RebuildStatus;

const NAMESPACE: [&str; 2] = [
    "/var/lib/molten/ledger/coordination/fabric-durability.redb",
    "/var/lib/molten/ledger/coordination/snapshots",
];

fn second() -> String {
    super::super::admission::testsupport::endpoints()[1].clone()
}

fn disk_loss(endpoint: &str, down_ms: u64) -> Mechanism {
    Mechanism::DiskLoss {
        endpoint: endpoint.into(),
        down_ms,
    }
}

fn selection(mechanism: Mechanism, heal_deadline_ms: u64) -> super::super::config::Selection {
    super::super::admission::testsupport::config(super::super::execution::drivertests::workload(
        super::super::admission::testsupport::fault(mechanism, heal_deadline_ms),
    ))
}

fn admitted() -> super::super::config::Admitted {
    super::super::config::admit(selection(disk_loss(&second(), 500), 10_000)).expect("admitted disk loss")
}

fn refused(mechanism: Mechanism, heal_deadline_ms: u64) -> Option<String> {
    super::super::config::admit(selection(mechanism, heal_deadline_ms)).err().map(|denial| denial.0)
}

// r[verify molten.consensus.live_disk_loss_fault]
#[test]
fn a_disk_loss_selection_is_admitted_only_for_one_cohort_member_within_the_generic_bounds() {
    assert!(super::super::config::admit(selection(disk_loss(&second(), 500), 10_000)).is_ok());
    let outside = refused(disk_loss("172.16.7.10:7500", 500), 10_000);
    assert_eq!(outside.as_deref(), Some("fault:unknown-fault-endpoint"));
    let over = refused(disk_loss(&second(), 10_001), 10_000);
    assert_eq!(over.as_deref(), Some("fault:fault-duration-exceeds-heal-deadline"));
    let long = refused(disk_loss(&second(), 500), 120_001);
    assert_eq!(long.as_deref(), Some("fault:invalid-fault-bound"));
    let mut several = serde_json::to_value(selection(disk_loss(&second(), 500), 10_000)).expect("selection");
    several["scenario"]["fault"]["fault"]["endpoints"] =
        serde_json::json!(super::super::admission::testsupport::endpoints());
    assert!(
        serde_json::from_value::<super::super::config::Selection>(several).is_err(),
        "one member, named once"
    );
}

// r[verify molten.testing.live_cohort_disk_loss]
#[test]
fn a_disk_loss_deletes_exactly_its_stopped_targets_raft_namespace() {
    let admitted = admitted();
    let selected = super::super::faults::select(&admitted, &disk_loss(&second(), 500))
        .expect("selected")
        .expect("a fault");
    assert_eq!((selected.id, selected.class, selected.hold_ms), ("disk-loss", "disk_loss", 500));
    let [target] = selected.targets.as_slice() else {
        panic!("one target: {:?}", selected.targets);
    };
    assert_eq!(target.endpoint, second());
    assert_eq!(super::super::faults::raft_namespace(&target.state_root), NAMESPACE);
    let wipes = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen = std::sync::Arc::clone(&wipes);
    let readiness = super::super::admission::testsupport::readiness_hook();
    let hook: super::super::simulated::Hook = Box::new(move |host, action| {
        if let super::super::actions::Action::Wipe { pid, paths } = action {
            seen.lock().expect("wipes").push((host.node.clone(), *pid != 0, paths.clone()));
        }
        readiness(host, action)
    });
    let outcome = super::super::execution::drivertests::drive(&admitted, Some(hook)).0.expect("driver completes");
    let planned = (target.node.clone(), true, NAMESPACE.map(String::from).to_vec());
    assert_eq!(*wipes.lock().expect("wipes"), vec![planned], "one wipe of a stopped process's namespace");
    let record: serde_json::Value = serde_json::from_slice(&outcome.campaign.effects["disk-loss"]).expect("record");
    let node = &record["nodes"][0];
    assert_eq!(
        node["wipe"],
        serde_json::json!({"paths":NAMESPACE,"removed":NAMESPACE,"absent":true,"refusal":null})
    );
    assert_eq!(node["rebuild"], serde_json::json!({"entered":true,"finished":true}));
    assert_ne!(node["restarted_pid"], node["before_pid"]);
}

// r[verify molten.testing.live_cohort_disk_loss]
// r[verify molten.testing.live_disk_loss_evidence]
#[test]
fn a_dry_run_disk_loss_whose_member_rebuilt_imports_as_disk_loss_evidence() {
    let admitted = admitted();
    let outcome = super::super::execution::drivertests::drive(
        &admitted,
        Some(super::super::admission::testsupport::readiness_hook()),
    )
    .0;
    let outcome = outcome.expect("driver completes");
    assert_eq!(outcome.issues, Vec::<String>::new());
    assert_eq!(outcome.classification(), "bounded-live-valid");
    let operator = crate::live_reliability::intake::Operator {
        fault: outcome.fault.clone(),
        checker: admitted.config.checker.clone(),
        reference_checker: None,
        identities: admitted.config.identities.clone(),
    };
    let intake = crate::live_reliability::intake::convert(&outcome.campaign, &operator).expect("intake");
    assert_eq!(intake.observed.faults[0].mechanism, "disk-loss");
    let receipt = super::super::execution::drivertests::import(&admitted, &outcome).expect("imported campaign");
    assert_eq!(receipt.status, "bounded-valid");
}

/// The cohort's client, with each unchallenged probe's rebuild report replaced by `report`.
struct Reporting<'a> {
    cohort: &'a super::super::simulated::Cohort,
    report: fn(Option<RebuildStatus>) -> Option<RebuildStatus>,
}

impl super::super::ports::Client for Reporting<'_> {
    fn sign(
        &self,
        request: &crate::live_reliability::protocol::Request,
        fence_term: u64,
    ) -> Result<crate::live_reliability::protocol::Request, String> {
        super::super::ports::Client::sign(self.cohort, request, fence_term)
    }

    fn send(
        &self,
        request: &crate::live_reliability::protocol::Request,
        target: &str,
    ) -> crate::live_reliability::protocol::Response {
        let mut response = super::super::ports::Client::send(self.cohort, request, target);
        response.rebuild = (self.report)(response.rebuild);
        response
    }
}

fn reported(report: fn(Option<RebuildStatus>) -> Option<RebuildStatus>) -> super::super::driver::Outcome {
    let admitted = admitted();
    let cohort = super::super::simulated::Cohort::new(
        &admitted.config,
        Some(super::super::admission::testsupport::readiness_hook()),
    );
    let client = Reporting {
        cohort: &cohort,
        report,
    };
    super::super::execution::drivertests::drive_with(&admitted, &cohort, &client)
        .0
        .expect("driver completes")
}

fn assert_refused(outcome: &super::super::driver::Outcome, issue: &str) {
    assert!(outcome.issues.contains(&issue.to_owned()), "{:?}", outcome.issues);
    assert_eq!(outcome.classification(), "bounded-live-incomplete");
    assert!(
        super::super::execution::drivertests::import(&admitted(), outcome).is_err(),
        "{issue} imports as nothing"
    );
}

// r[verify molten.testing.live_cohort_disk_loss]
// r[verify molten.testing.live_disk_loss_evidence]
#[test]
fn a_disk_loss_whose_wipe_or_rebuild_was_not_observed_is_not_evidence() {
    let readiness = super::super::admission::testsupport::readiness_hook();
    let kept: super::super::simulated::Hook = Box::new(move |host, action| match action {
        super::super::actions::Action::Wipe { .. } => {
            Some(super::super::simulated::output(1, super::super::simulated::CommandStreams {
                stdout: "",
                stderr: "rm: Permission denied",
            }))
        }
        _ => readiness(host, action),
    });
    let outcome = super::super::execution::drivertests::drive(&admitted(), Some(kept)).0.expect("driver completes");
    assert_refused(&outcome, "fault-not-applied");
    assert_refused(&outcome, "fault-not-observed");
    // A member that never reports a rebuild started as a voter: its state was not lost.
    assert_refused(&reported(|_| None), "fault-not-applied");
    // A member stuck rebuilding never recovered.
    let stuck = reported(|report| report.map(|_| RebuildStatus::Rebuilding));
    assert_refused(&stuck, "fault-not-recovered");
    assert!(!stuck.issues.contains(&"fault-not-applied".to_owned()), "{:?}", stuck.issues);
}

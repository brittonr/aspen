//! End-to-end dry runs of the workload driver over the in-memory guest cohort, through the same
//! `intake::convert` and `evidence::import` a live campaign feeds. Readiness answers come from
//! independently signed fixture probes; no checker executable is mocked.

type Mechanism = crate::live_reliability::fault::Mechanism;

pub(super) fn workload(fault: crate::live_reliability::fault::Profile) -> super::config::Scenario {
    super::config::Scenario::Workload {
        fault,
        snapshot_catch_up: false,
    }
}

/// Runs the driver and returns its outcome plus the provider effect log.
pub(super) fn drive(
    admitted: &super::config::Admitted,
    hook: Option<super::simulated::Hook>,
) -> (Result<super::driver::Outcome, super::Denial>, String) {
    let cohort = super::simulated::Cohort::new(&admitted.config, hook);
    drive_with(admitted, &cohort, &cohort)
}

/// Runs the driver over `cohort`, with `client` answering the public protocol.
pub(super) fn drive_with(
    admitted: &super::config::Admitted,
    cohort: &super::simulated::Cohort,
    client: &dyn super::ports::Client,
) -> (Result<super::driver::Outcome, super::Denial>, String) {
    let checker = super::testsupport::ValidChecker;
    let ports = super::ports::Bindings {
        remote: cohort,
        client,
        clock: cohort,
        checker: &checker,
    };
    let session = super::effects::Session::new(admitted, ports);
    let outcome = super::driver::workload(&session);
    (outcome, String::from_utf8(session.effects_jsonl()).expect("utf-8 effects"))
}

/// Intake then import, with the expected document re-read through JSON as the CLI does.
pub(super) fn import(
    admitted: &super::config::Admitted,
    outcome: &super::driver::Outcome,
) -> Result<crate::live_reliability::evidence::ExternalReceipt, String> {
    let config = &admitted.config;
    let operator = crate::live_reliability::intake::Operator {
        fault: outcome.fault.clone(),
        checker: config.checker.clone(),
        reference_checker: None,
        identities: config.identities.clone(),
    };
    let intake =
        crate::live_reliability::intake::convert(&outcome.campaign, &operator).map_err(|issue| format!("{issue:?}"))?;
    let expected = serde_json::to_value(&intake.expected).expect("expected json");
    let field = |name: &str| expected[name].clone();
    let observed = intake.observed;
    let checked = crate::live_reliability::checker::CheckedReport {
        history_ref: crate::live_reliability::checker::canonical_ref(&observed.history).expect("history ref"),
        report_ref: crate::live_reliability::checker::canonical_ref(&observed.report).expect("report ref"),
        checker_ref: config.checker.checker_ref.clone(),
        executable_blake3: config.checker.executable_blake3.clone(),
        report: observed.report.clone(),
    };
    let expected = crate::live_reliability::evidence::Expected {
        admitted: admitted.profile.clone(),
        plan: serde_json::from_value(field("plan")).expect("plan"),
        fault: serde_json::from_value(field("fault")).expect("fault"),
        identities: serde_json::from_value(field("identities")).expect("identities"),
        endpoints: serde_json::from_value(field("endpoints")).expect("endpoints"),
        max_events: serde_json::from_value(field("max_events")).expect("max events"),
        max_witness_bytes: serde_json::from_value(field("max_witness_bytes")).expect("max witness"),
        max_recovery_ms: serde_json::from_value(field("max_recovery_ms")).expect("max recovery"),
        checked,
        reference_checked: None,
        readiness: serde_json::from_value(field("readiness")).expect("readiness"),
    };
    crate::live_reliability::evidence::import(&expected, &observed).map_err(|issue| format!("{issue:?}"))
}

fn assert_imports(mechanism: Mechanism, heal_deadline_ms: u64) -> String {
    let admitted = super::testsupport::admitted(workload(super::testsupport::fault(mechanism, heal_deadline_ms)));
    let (outcome, effects) = drive(&admitted, Some(super::testsupport::readiness_hook()));
    let outcome = outcome.expect("driver completes");
    assert_eq!(outcome.issues, Vec::<String>::new());
    assert_eq!(outcome.classification(), "bounded-live-valid");
    let receipt = import(&admitted, &outcome).expect("imported campaign");
    assert_eq!(receipt.status, "bounded-valid");
    effects
}

// r[verify molten.testing.live_cohort_campaign]
#[test]
fn dry_run_campaigns_of_every_fault_kind_import_as_bounded_evidence() {
    let [a, b, c] = [0, 1, 2].map(|index| super::testsupport::endpoints()[index].clone());
    assert_imports(Mechanism::NoFault, 10_000);
    let partition = Mechanism::TemporaryPartition {
        left: vec![a.clone()],
        right: vec![b.clone(), c],
        duration_ms: 500,
    };
    let effects = assert_imports(partition, 10_000);
    assert!(effects.contains("nft create table inet molten-fault"), "{effects}");
    assert!(effects.contains("nft delete table inet molten-fault"), "{effects}");
    let effects = assert_imports(
        Mechanism::ProcessRestart {
            endpoint: a.clone(),
            down_ms: 500,
        },
        10_000,
    );
    assert!(effects.contains("systemctl kill -s SIGKILL molten-coordination.service"), "{effects}");
    assert_imports(
        Mechanism::MajorityStop {
            endpoints: vec![a.clone(), b.clone()],
            down_ms: 500,
        },
        10_000,
    );
    let effects = assert_imports(
        Mechanism::VmReboot {
            endpoint: b.clone(),
            down_ms: 500,
        },
        60_000,
    );
    assert!(effects.contains("\"target\":\"root@172.16.1.10\",\"command\":\"systemctl reboot\""), "{effects}");
    let effects = assert_imports(
        Mechanism::VmPowerLoss {
            endpoint: b,
            down_ms: 500,
        },
        60_000,
    );
    let kill = "\"target\":\"root@192.168.1.239\",\"command\":\"systemctl kill -s SIGKILL \
                cloud-hypervisor-molten-aspen1.service";
    assert!(effects.contains(kill), "{effects}");
}

// r[verify molten.testing.live_cohort_campaign]
#[test]
fn residual_fault_table_or_inactive_unit_refuses_the_run_before_any_effect() {
    let endpoint = super::testsupport::endpoints()[0].clone();
    let admitted = super::testsupport::admitted(workload(super::testsupport::fault(
        Mechanism::ProcessRestart { endpoint, down_ms: 500 },
        10_000,
    )));
    let residual: super::simulated::Hook = Box::new(|_, action| {
        (*action == super::actions::Action::Residual).then(|| super::simulated::output(1, "", "table exists"))
    });
    let (outcome, effects) = drive(&admitted, Some(residual));
    assert_eq!(outcome.err(), Some(super::Denial::new("preflight-residual-fault-table")));
    assert!(!effects.contains("SIGKILL"), "{effects}");
    let inactive: super::simulated::Hook = Box::new(|_, action| {
        (*action == super::actions::Action::ActivePid).then(|| super::simulated::output(3, "", "inactive"))
    });
    assert_eq!(drive(&admitted, Some(inactive)).0.err(), Some(super::Denial::new("preflight-unit-inactive")));
}

// r[verify molten.testing.live_cohort_campaign]
#[test]
fn unobserved_fault_or_missing_readiness_is_stated_and_refused_at_intake() {
    let endpoint = super::testsupport::endpoints()[0].clone();
    let admitted = super::testsupport::admitted(workload(super::testsupport::fault(
        Mechanism::ProcessRestart { endpoint, down_ms: 500 },
        10_000,
    )));
    let readiness = super::testsupport::readiness_hook();
    let survives: super::simulated::Hook = Box::new(move |host, action| match action {
        super::actions::Action::Vanished { .. } => Some(super::simulated::output(1, "", "still running")),
        _ => readiness(host, action),
    });
    let outcome = drive(&admitted, Some(survives)).0.expect("driver completes");
    assert!(outcome.issues.contains(&"fault-not-observed".to_owned()), "{:?}", outcome.issues);
    assert_eq!(outcome.classification(), "bounded-live-incomplete");
    assert!(import(&admitted, &outcome).is_err());
    let outcome = drive(&admitted, None).0.expect("driver completes without readiness material");
    assert!(outcome.issues.contains(&"readiness-incomplete".to_owned()), "{:?}", outcome.issues);
    assert_eq!(import(&admitted, &outcome).err(), Some("Readiness".to_owned()));
}

fn long_register(write_weight: u32) -> crate::live_reliability::profile::Register {
    let mut register = super::testsupport::register();
    (register.operations, register.control_operations, register.read_weight, register.write_weight) =
        (3_072, 256, 1, write_weight);
    register.evidence.max_events = 2 * 3_072;
    register.evidence.max_uncertain = 64;
    register
}

// r[verify molten.testing.live_cohort_campaign]
#[test]
fn snapshot_catch_up_needs_one_member_down_and_more_writes_than_the_snapshot_threshold() {
    let plan = |register| {
        let admitted = crate::live_reliability::profile::admit(&register).expect("admitted long register");
        crate::live_reliability::generator::generate(&admitted).expect("plan")
    };
    let restart = Mechanism::ProcessRestart {
        endpoint: super::testsupport::endpoints()[0].clone(),
        down_ms: 500,
    };
    let writes = super::workload::require_snapshot_catch_up(&plan(long_register(15)), &restart).expect("catch-up plan");
    assert!(writes > super::workload::SNAPSHOT_THRESHOLD_ENTRIES, "{writes}");
    let short = super::workload::require_snapshot_catch_up(&plan(super::testsupport::register()), &restart);
    assert!(short.is_err_and(|denial| denial.0.starts_with("snapshot-catch-up-writes:")));
    let read_heavy = super::workload::require_snapshot_catch_up(&plan(long_register(1)), &restart);
    assert!(read_heavy.is_err());
    let partition = Mechanism::NoFault;
    assert_eq!(
        super::workload::require_snapshot_catch_up(&plan(long_register(15)), &partition).err(),
        Some(super::Denial::new("snapshot-catch-up-needs-one-member-down"))
    );
}

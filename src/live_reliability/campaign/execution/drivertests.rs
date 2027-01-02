//! End-to-end dry runs of the workload driver over the in-memory guest cohort, through the same
//! `intake::convert` and `evidence::import` a live campaign feeds. Readiness answers come from
//! independently signed fixture probes; no checker executable is mocked.

type Mechanism = crate::live_reliability::fault::Mechanism;

pub(in super::super) fn workload(fault: crate::live_reliability::fault::Profile) -> super::super::config::Scenario {
    super::super::config::Scenario::Workload { fault }
}

/// Runs the driver and returns its outcome plus the provider effect log.
pub(in super::super) fn drive(
    admitted: &super::super::config::Admitted,
    hook: Option<super::super::simulated::Hook>,
) -> (Result<super::super::driver::Outcome, super::super::Denial>, String) {
    let cohort = super::super::simulated::Cohort::new(&admitted.config, hook);
    drive_with(admitted, &cohort, &cohort)
}

/// Runs the driver over `cohort`, with `client` answering the public protocol.
pub(in super::super) fn drive_with(
    admitted: &super::super::config::Admitted,
    cohort: &super::super::simulated::Cohort,
    client: &dyn super::super::ports::Client,
) -> (Result<super::super::driver::Outcome, super::super::Denial>, String) {
    let checker = super::super::admission::testsupport::ValidChecker;
    let ports = super::super::ports::Bindings {
        remote: cohort,
        client,
        clock: cohort,
        checker: &checker,
    };
    let session = super::super::effects::Session::new(admitted, ports);
    let outcome = super::super::driver::workload(&session);
    (outcome, String::from_utf8(session.effects_jsonl()).expect("utf-8 effects"))
}

/// Intake then import, with the expected document re-read through JSON as the CLI does.
pub(in super::super) fn import(
    admitted: &super::super::config::Admitted,
    outcome: &super::super::driver::Outcome,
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
    debug_assert!(!expected.checked.history_ref.is_empty());
    debug_assert!(!expected.checked.report_ref.is_empty());
    crate::live_reliability::evidence::import(&expected, &observed).map_err(|issue| format!("{issue:?}"))
}

fn assert_imports(mechanism: Mechanism, heal_deadline_ms: u64) -> String {
    let admitted = super::super::admission::testsupport::admitted(workload(
        super::super::admission::testsupport::fault(mechanism, heal_deadline_ms),
    ));
    let (outcome, effects) = drive(&admitted, Some(super::super::admission::testsupport::readiness_hook()));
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
    let [a, b, c] = [0, 1, 2].map(|index| super::super::admission::testsupport::endpoints()[index].clone());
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
            snapshot_catch_up: false,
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
    let endpoint = super::super::admission::testsupport::endpoints()[0].clone();
    let admitted =
        super::super::admission::testsupport::admitted(workload(super::super::admission::testsupport::fault(
            Mechanism::ProcessRestart {
                endpoint,
                down_ms: 500,
                snapshot_catch_up: false,
            },
            10_000,
        )));
    let residual: super::super::simulated::Hook = Box::new(|_, action| {
        (*action == super::super::actions::Action::Residual).then(|| {
            super::super::simulated::output(1, super::super::simulated::CommandStreams {
                stdout: "",
                stderr: "table exists",
            })
        })
    });
    let (outcome, effects) = drive(&admitted, Some(residual));
    assert_eq!(outcome.err(), Some(super::super::Denial::new("preflight-residual-fault-table")));
    assert!(!effects.contains("SIGKILL"), "{effects}");
    let inactive: super::super::simulated::Hook = Box::new(|_, action| {
        (*action == super::super::actions::Action::ActivePid).then(|| {
            super::super::simulated::output(3, super::super::simulated::CommandStreams {
                stdout: "",
                stderr: "inactive",
            })
        })
    });
    assert_eq!(drive(&admitted, Some(inactive)).0.err(), Some(super::super::Denial::new("preflight-unit-inactive")));
}

// r[verify molten.testing.live_cohort_campaign]
#[test]
fn unobserved_fault_or_missing_readiness_is_stated_and_refused_at_intake() {
    let endpoint = super::super::admission::testsupport::endpoints()[0].clone();
    let admitted =
        super::super::admission::testsupport::admitted(workload(super::super::admission::testsupport::fault(
            Mechanism::ProcessRestart {
                endpoint,
                down_ms: 500,
                snapshot_catch_up: false,
            },
            10_000,
        )));
    let readiness = super::super::admission::testsupport::readiness_hook();
    let survives: super::super::simulated::Hook = Box::new(move |host, action| match action {
        super::super::actions::Action::Vanished { .. } => {
            Some(super::super::simulated::output(1, super::super::simulated::CommandStreams {
                stdout: "",
                stderr: "still running",
            }))
        }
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

// r[verify molten.consensus.live_catch_up_heal_deadline]
#[test]
fn driver_refuses_a_catch_up_restart_over_a_short_plan_before_any_effect() {
    let restart = |snapshot_catch_up| Mechanism::ProcessRestart {
        endpoint: super::super::admission::testsupport::endpoints()[0].clone(),
        down_ms: 500,
        snapshot_catch_up,
    };
    let mut catch_up = super::super::admission::testsupport::admitted(workload(
        super::super::admission::testsupport::fault(restart(false), 10_000),
    ));
    catch_up.config.scenario = workload(super::super::admission::testsupport::fault(restart(true), 10_000));
    let (outcome, effects) = drive(&catch_up, Some(super::super::admission::testsupport::readiness_hook()));
    let plan = crate::live_reliability::generator::generate(&catch_up.profile).expect("plan");
    let writes = crate::live_reliability::fault::catch_up_writes(&plan);
    let denial = super::super::Denial::new(format!("fault:catch-up-below-snapshot-threshold:{writes}"));
    assert_eq!(outcome.err(), Some(denial));
    assert!(!effects.contains("SIGKILL"), "{effects}");
}

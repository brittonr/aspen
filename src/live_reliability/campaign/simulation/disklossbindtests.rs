//! A disk loss stops and deletes nothing unless its ssh destination is the selected member, and
//! the dry-run cohort counts no rebuilding member as a voter.

fn second() -> String {
    super::super::admission::testsupport::endpoints()[1].clone()
}

fn disk_loss() -> super::super::config::Scenario {
    let mechanism = crate::live_reliability::fault::Mechanism::DiskLoss {
        endpoint: second(),
        down_ms: 500,
    };
    super::super::execution::drivertests::workload(super::super::admission::testsupport::fault(mechanism, 10_000))
}

/// Runs the disk loss over `admitted` and returns the outcome, the effect log and the record's
/// target node.
fn refused_run(
    admitted: &super::super::config::Admitted,
    hook: super::super::simulated::Hook,
) -> (super::super::driver::Outcome, String, serde_json::Value) {
    let (outcome, effects) = super::super::execution::drivertests::drive(admitted, Some(hook));
    let outcome = outcome.expect("driver completes");
    let record: serde_json::Value = serde_json::from_slice(&outcome.campaign.effects["disk-loss"]).expect("record");
    (outcome, effects, record["nodes"][0].clone())
}

struct RefusalExpectation<'a> {
    effects: &'a str,
    refusal: &'a str,
}

fn assert_nothing_stopped(
    outcome: &super::super::driver::Outcome,
    node: &serde_json::Value,
    expected: RefusalExpectation<'_>,
) {
    let effects = expected.effects;
    assert!(!effects.contains("SIGKILL"), "nothing stopped: {effects}");
    assert!(!effects.contains("rm -rf --"), "nothing deleted: {effects}");
    assert_eq!(node["wipe"]["refusal"], expected.refusal);
    assert!(outcome.issues.contains(&"fault-not-applied".to_owned()), "{:?}", outcome.issues);
    assert!(
        super::super::execution::drivertests::import(
            &super::super::admission::testsupport::admitted(disk_loss()),
            outcome
        )
        .is_err()
    );
}

// r[verify molten.testing.live_cohort_disk_loss]
#[test]
fn a_disk_loss_whose_ssh_destination_is_another_member_stops_and_deletes_nothing() {
    let mut swapped = super::super::admission::testsupport::config(disk_loss());
    let first = swapped.hosts[0].ssh.clone();
    swapped.hosts[0].ssh = std::mem::replace(&mut swapped.hosts[1].ssh, first);
    let admitted = super::super::config::admit(swapped).expect("swapped ssh targets pass admission");
    let (outcome, effects, node) = refused_run(&admitted, super::super::admission::testsupport::readiness_hook());
    assert_nothing_stopped(&outcome, &node, RefusalExpectation {
        effects: &effects,
        refusal: "ssh-destination-is-not-the-member",
    });
}

// r[verify molten.testing.live_cohort_disk_loss]
#[test]
fn a_disk_loss_whose_unit_serves_another_state_root_stops_and_deletes_nothing() {
    let admitted = super::super::admission::testsupport::admitted(disk_loss());
    let readiness = super::super::admission::testsupport::readiness_hook();
    let elsewhere: super::super::simulated::Hook = Box::new(move |host, action| match action {
        super::super::actions::Action::Identify => {
            Some(super::super::simulated::output(0, super::super::simulated::CommandStreams {
                stdout: &format!(
                    "addresses={}\nexec={{ argv[]=molten reliability service serve --state-root /srv/molten ; }}\n",
                    host.peer_address
                ),
                stderr: "",
            }))
        }
        _ => readiness(host, action),
    });
    let (outcome, effects, node) = refused_run(&admitted, elsewhere);
    assert_nothing_stopped(&outcome, &node, RefusalExpectation {
        effects: &effects,
        refusal: "unit-state-root-differs",
    });
}

// r[verify molten.testing.live_cohort_disk_loss]
#[test]
fn a_rebuilding_member_is_no_voter_in_the_dry_run_quorum() {
    let admitted = super::super::admission::testsupport::admitted(disk_loss());
    let cohort = super::super::simulated::Cohort::new(&admitted.config, None).with_election_ms(1_000);
    let checker = super::super::admission::testsupport::ValidChecker;
    let ports = super::super::ports::Bindings {
        remote: &cohort,
        client: &cohort,
        clock: &cohort,
        checker: &checker,
    };
    let session = super::super::effects::Session::new(&admitted, ports);
    let [leader, lost, survivor] = [0, 1, 2].map(|index| admitted.config.hosts[index].clone());
    let pid = session.run(&lost, &super::super::actions::Action::MainPid).text().parse().expect("pid");
    session.run(&lost, &super::super::actions::Action::KillStop);
    let paths = super::super::faults::raft_namespace(&lost.state_root);
    assert!(session.run(&lost, &super::super::actions::Action::Wipe { pid, paths }).is_success());
    session.run(&lost, &super::super::actions::Action::Start);
    session.run(&leader, &super::super::actions::Action::KillStop);
    super::super::ports::Clock::sleep_ms(&cohort, 1_500);
    let view = super::super::workload::probe_view(&session, &survivor.endpoint).expect("the survivor answers");
    assert_eq!(view.1, None, "one voter and a rebuilding member elect no leader");
    assert!(
        super::super::workload::probe_view(&session, &lost.endpoint).is_some(),
        "the rebuilding member answers"
    );
    let is_led = session.wait_until(10_000, |session| {
        super::super::workload::probe_view(session, &survivor.endpoint).is_some_and(|(_, leader)| leader.is_some())
    });
    assert!(is_led, "once rebuilt the member votes and the pair elects");
}

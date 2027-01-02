//! Bounded retries through the dry-run cohort: which outcomes a retry may follow, the attempt and
//! time bounds, the history's retry chain, and the R2-shaped leader-kill and majority-stop
//! campaigns under the deployed workload profile.

type Mechanism = crate::live_reliability::fault::Mechanism;
type PublicOutcome = crate::live_reliability::history::PublicOutcome;

/// The cohort's public client, except that the first `lost` attempts of operation `id` lose their
/// response before the cohort sees them, which the controller observes as `info`.
struct Lossy<'a> {
    cohort: &'a super::super::simulated::Cohort,
    id: String,
    lost: std::sync::atomic::AtomicU32,
}

impl<'a> Lossy<'a> {
    fn new(cohort: &'a super::super::simulated::Cohort, id: &str, lost: u32) -> Self {
        Self {
            cohort,
            id: id.into(),
            lost: std::sync::atomic::AtomicU32::new(lost),
        }
    }
}

impl super::super::ports::Client for Lossy<'_> {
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
        let id = request.operation.as_ref().and_then(|operation| operation["id"].as_str());
        let order = std::sync::atomic::Ordering::SeqCst;
        if id == Some(self.id.as_str()) && self.lost.fetch_update(order, order, |lost| lost.checked_sub(1)).is_ok() {
            return crate::live_reliability::protocol::uncertain(request, "scripted-lost-response".into());
        }
        super::super::ports::Client::send(self.cohort, request, target)
    }
}

/// The test cohort admitting three attempts per operation.
fn retrying(timeout_ms: u64) -> super::super::config::Admitted {
    let fault = super::super::admission::testsupport::fault(Mechanism::NoFault, 10_000);
    let mut config =
        super::super::admission::testsupport::config(super::super::execution::drivertests::workload(fault));
    config.profile.evidence.max_attempts_per_operation = 3;
    config.profile.recovery.timeout_ms = timeout_ms;
    super::super::config::admit(config).expect("admitted campaign config")
}

fn operation(
    admitted: &super::super::config::Admitted,
    function: crate::live_reliability::generator::Function,
) -> crate::live_reliability::generator::PlannedOperation {
    let plan = crate::live_reliability::generator::generate(&admitted.profile).expect("plan");
    let control = usize::try_from(admitted.config.profile.control_operations).expect("control operations");
    plan.operations[..control]
        .iter()
        .find(|operation| operation.function == function)
        .expect("operation")
        .clone()
}

/// `operation`'s attempts over `cohort` with `client`.
fn retried(
    admitted: &super::super::config::Admitted,
    cohort: &super::super::simulated::Cohort,
    client: &dyn super::super::ports::Client,
    operation: &crate::live_reliability::generator::PlannedOperation,
) -> Vec<super::super::recorder::Attempt> {
    let checker = super::super::admission::testsupport::ValidChecker;
    let ports = super::super::ports::Bindings {
        remote: cohort,
        client,
        clock: cohort,
        checker: &checker,
    };
    let session = super::super::effects::Session::new(admitted, ports);
    super::super::workload::retried(&session, operation, crate::live_reliability::protocol::Phase::Invoke).attempts
}

fn serving(admitted: &super::super::config::Admitted) -> super::super::simulated::Cohort {
    super::super::simulated::Cohort::new(&admitted.config, Some(super::super::admission::testsupport::readiness_hook()))
}

fn outcomes(attempts: &[super::super::recorder::Attempt]) -> Vec<(u32, PublicOutcome)> {
    attempts.iter().map(|attempt| (attempt.ordinal, attempt.outcome.clone())).collect()
}

fn events(outcome: &super::super::driver::Outcome) -> Vec<serde_json::Value> {
    let history: serde_json::Value = serde_json::from_slice(&outcome.campaign.history).expect("history");
    history["events"].as_array().expect("events").clone()
}

// r[verify molten.testing.live_cohort_bounded_retries]
#[test]
fn an_uncertain_read_answered_on_its_third_attempt_records_a_linked_retry_chain() {
    let admitted = retrying(30_000);
    let read = operation(&admitted, crate::live_reliability::generator::Function::Read);
    let cohort = serving(&admitted);
    let attempts = retried(&admitted, &cohort, &Lossy::new(&cohort, &read.id, 2), &read);
    let ordinals: Vec<(u32, PublicOutcome)> = outcomes(&attempts);
    assert_eq!(ordinals[..2], [(0, PublicOutcome::Timeout), (1, PublicOutcome::Timeout)]);
    assert!(matches!(ordinals[2], (2, PublicOutcome::Acknowledged(Some(_)))), "{ordinals:?}");
    let cohort = super::super::simulated::Cohort::new(
        &admitted.config,
        Some(super::super::admission::testsupport::readiness_hook()),
    );
    let lossy = Lossy::new(&cohort, &read.id, 2);
    let (outcome, _) = super::super::execution::drivertests::drive_with(&admitted, &cohort, &lossy);
    let outcome = outcome.expect("driver completes");
    assert_eq!(outcome.issues, Vec::<String>::new(), "the history validates");
    let chain: Vec<(serde_json::Value, serde_json::Value)> = events(&outcome)
        .iter()
        .filter(|event| event["kind"] == "invoke" && event["logical_operation_id"] == read.id.as_str())
        .map(|event| (event["attempt_id"].clone(), event["retry_of_attempt"].clone()))
        .collect();
    let attempt = |ordinal| serde_json::Value::from(crate::live_reliability::history::attempt_id(&read, ordinal));
    assert_eq!(chain, [
        (attempt(0), serde_json::Value::Null),
        (attempt(1), attempt(0)),
        (attempt(2), attempt(1))
    ]);
    let receipt = super::super::execution::drivertests::import(&admitted, &outcome).expect("imported campaign");
    assert_eq!(receipt.status, "bounded-valid");
}

// r[verify molten.testing.live_cohort_bounded_retries]
#[test]
fn exhausted_attempts_or_the_recovery_timeout_leave_the_last_outcome() {
    let admitted = retrying(30_000);
    let read = operation(&admitted, crate::live_reliability::generator::Function::Read);
    let cohort = serving(&admitted);
    let lossy = Lossy::new(&cohort, &read.id, 5);
    let attempts = retried(&admitted, &cohort, &lossy, &read);
    assert_eq!(outcomes(&attempts), [0, 1, 2].map(|ordinal| (ordinal, PublicOutcome::Timeout)));
    assert_eq!(lossy.lost.load(std::sync::atomic::Ordering::SeqCst), 2, "no attempt beyond the admitted three");
    // A 300 ms recovery timeout admits one 250 ms probe interval, so one retry.
    let bounded = retrying(300);
    let cohort = super::super::simulated::Cohort::new(&bounded.config, None);
    let read = operation(&bounded, crate::live_reliability::generator::Function::Read);
    let attempts = retried(&bounded, &cohort, &Lossy::new(&cohort, &read.id, 5), &read);
    assert_eq!(outcomes(&attempts), [0, 1].map(|ordinal| (ordinal, PublicOutcome::Timeout)));
    let span_ns = attempts[1].started_ns - attempts[0].started_ns;
    assert!(span_ns <= 300 * super::super::effects::NS_PER_MS, "{span_ns}");
    assert!(span_ns >= 250 * super::super::effects::NS_PER_MS, "{span_ns}");
}

// r[verify molten.testing.live_cohort_bounded_retries]
#[test]
fn only_denied_writes_and_reads_an_answering_endpoint_leaves_uncertain_are_retried() {
    let admitted = retrying(30_000);
    let write = operation(&admitted, crate::live_reliability::generator::Function::Write);
    let cohort = serving(&admitted);
    let attempts = retried(&admitted, &cohort, &Lossy::new(&cohort, &write.id, 2), &write);
    assert_eq!(outcomes(&attempts), [(0, PublicOutcome::Timeout)], "an uncertain write is final");
    // With its endpoint down a write is denied before any effect (no fence term) and retried.
    let host = admitted.serving(&write.endpoint).expect("write endpoint").clone();
    let down = serving(&admitted);
    super::super::ports::Remote::run(&down, &admitted.config, &host, &super::super::actions::Action::KillStop);
    let attempts = retried(&admitted, &down, &down, &write);
    assert_eq!(outcomes(&attempts), [0, 1, 2].map(|ordinal| (ordinal, PublicOutcome::PreEffectDenied)));
    // A read of a member that is down stays uncertain once: its endpoint answers no probe.
    let read = operation(&admitted, crate::live_reliability::generator::Function::Read);
    let host = admitted.serving(&read.endpoint).expect("read endpoint").clone();
    let down = serving(&admitted);
    super::super::ports::Remote::run(&down, &admitted.config, &host, &super::super::actions::Action::KillStop);
    let attempts = retried(&admitted, &down, &down, &read);
    assert_eq!(outcomes(&attempts), [(0, PublicOutcome::Timeout)]);
}

/// `config/live-reliability/profile.ncl`, unmodified, over the test cohort's endpoints.
fn deployed(mechanism: Mechanism) -> super::super::config::Admitted {
    let fault = crate::live_reliability::fault::Profile {
        fault: mechanism,
        heal_deadline_ms: 120_000,
        recovery_deadline_ms: 60_000,
        stable_membership_ms: 500,
        final_read_deadline_ms: 30_000,
    };
    let mut config =
        super::super::admission::testsupport::config(super::super::execution::drivertests::workload(fault));
    config.profile = serde_json::from_value(serde_json::json!({"schema":"molten.live-register-profile.v1",
        "group":"live-register-group","service":"service-registry","keys":["live-register"],"initial_value":null,
        "values":[1,2,3],"generator_ref":super::super::admission::testsupport::reference("generator"),
        "adapter_ref":super::super::admission::testsupport::reference("adapter"),"model_ref":super::super::admission::testsupport::reference("model"),
        "outcome_ref":super::super::admission::testsupport::reference("outcome"),"seed":29,"read_weight":1,"write_weight":1,
        "clients":["client-a","client-b"],"endpoints":super::super::admission::testsupport::endpoints(),"concurrency":2,
        "operations":32,"control_operations":8,"consistency_model":"register",
        "recovery":{"timeout_ms":30_000,"stable_membership_observations":3,"require_all_endpoint_reads":true},
        "evidence":{"max_attempts_per_operation":3,"max_events":256,"max_uncertain":16,"max_bytes":8_388_608,
        "checker_states":50_000,"checker_branches":100_000,"checker_memo_bytes":8_388_608,
        "checker_reductions":256}}))
    .expect("deployed profile");
    config.timing = super::super::config::Timing {
        request_deadline_ms: 10_000,
        probe_interval_ms: 250,
        reboot_return_ms: 600_000,
    };
    let admitted = super::super::config::admit(config).expect("admitted deployed campaign");
    debug_assert_eq!(admitted.profile.profile().evidence.max_attempts_per_operation, 3);
    debug_assert_eq!(admitted.profile.profile().evidence.max_uncertain, 16);
    admitted
}

/// Runs `mechanism` against the deployed profile with the leader on the first member; returns the
/// count of uncertain completions after asserting that every one came from a member that was
/// `down` (a follower forwarding to the killed leader answers a pre-effect denial instead) and that
/// the campaign imports.
fn uncertain_after(mechanism: Mechanism, down: &[String]) -> usize {
    let admitted = deployed(mechanism);
    let cohort = serving(&admitted);
    let leader = super::super::admission::testsupport::node("172.16.0.10");
    let checker = super::super::admission::testsupport::ValidChecker;
    let ports = super::super::ports::Bindings {
        remote: &cohort,
        client: &cohort,
        clock: &cohort,
        checker: &checker,
    };
    let agreed = super::super::verify::agreement(&super::super::effects::Session::new(&admitted, ports));
    assert_eq!(agreed.map(|agreed| agreed.leader), Some(leader), "the fault takes the leader down");
    let (outcome, _) = super::super::execution::drivertests::drive_with(&admitted, &cohort, &cohort);
    let outcome = outcome.expect("driver completes");
    let events = events(&outcome);
    let plan = crate::live_reliability::generator::generate(&admitted.profile).expect("plan");
    let endpoint = |attempt: &str| {
        let operation =
            plan.operations.iter().find(|operation| attempt.starts_with(&format!("{}:attempt:", operation.id)));
        operation.map(|operation| operation.endpoint.clone()).expect("planned attempt")
    };
    let uncertain: Vec<String> = events
        .iter()
        .filter(|event| event["kind"] == "complete" && event["outcome"] == "info")
        .map(|event| endpoint(event["attempt_id"].as_str().expect("attempt id")))
        .collect();
    let followers: Vec<&String> = uncertain.iter().filter(|endpoint| !down.contains(endpoint)).collect();
    assert_eq!(followers, Vec::<&String>::new(), "uncertain outcomes on members that stayed up");
    assert_eq!(outcome.issues, Vec::<String>::new(), "within max_uncertain = 16 and every other bound");
    assert!(events.iter().any(|event| event["kind"] == "invoke" && !event["retry_of_attempt"].is_null()));
    let receipt = super::super::execution::drivertests::import(&admitted, &outcome).expect("imported campaign");
    assert_eq!(receipt.status, "bounded-valid");
    uncertain.len()
}

// r[verify molten.testing.live_cohort_bounded_retries]
// r[verify molten.consensus.reliability_pre_effect_routing]
#[test]
fn r2_shaped_leader_kill_and_majority_stop_stay_within_the_deployed_uncertainty_bound() {
    let [a, b] = [0, 1].map(|index| super::super::admission::testsupport::endpoints()[index].clone());
    let restart = uncertain_after(
        Mechanism::ProcessRestart {
            endpoint: a.clone(),
            down_ms: 5_000,
            snapshot_catch_up: false,
        },
        std::slice::from_ref(&a),
    );
    let stopped = [a, b];
    let majority = uncertain_after(
        Mechanism::MajorityStop {
            endpoints: stopped.to_vec(),
            down_ms: 5_000,
        },
        &stopped,
    );
    assert!(restart <= 16, "process-restart: {restart} uncertain outcomes");
    assert!(majority <= 16, "majority-stop: {majority} uncertain outcomes");
}

//! A bundled run authenticated against the environment declaration's keys and its retained
//! selection: readiness proofs under the declared probe keys and the expected challenge, replay
//! requests under the declared client key with responses bound to them, one scenario family the
//! selection names, and replay and runbook content that covers the selected cohort and plan.

type Issue = super::super::bundle::Issue;
type Files = super::super::content::contentfixtures::Files;
type Site = super::super::content::contentfixtures::Site;
type Scenario = crate::live_reliability::intake::fixture::Scenario;
type Request = crate::live_reliability::protocol::Request;

const REPLAY: &str = "replay-transcript.json";

/// The outcome of a `class` bundle of `run` as `run-a`, judged against `declaration`.
fn judged_against(class: &str, run: Files, declaration: &serde_json::Value) -> Result<String, Issue> {
    let (input, files) = super::super::content::contentfixtures::bundled(class, &Site::fixture(), vec![("run-a", run)]);
    let declaration = crate::fabric_consistency::raft::source::parse_declaration(declaration).expect("declaration");
    let outcome = super::super::bundle::assemble(&input, &declaration, &mut |path: &str| {
        files.get(path).cloned().ok_or(Issue::Read)
    });
    outcome.map(|assembled| assembled.evidence_ref)
}

/// The outcome against the fixture cohort's own declaration.
fn judged(class: &str, run: Files) -> Result<String, Issue> {
    judged_against(
        class,
        run,
        &super::super::admission::contentselections::declaration_document(
            super::super::content::contentfixtures::ENVIRONMENT,
        ),
    )
}

fn restart() -> Files {
    super::super::content::contentfixtures::workload(Scenario::restart(), "run-a", &Site::fixture())
}

fn replay() -> Files {
    super::super::content::contentfixtures::replay("run-a", &Site::fixture())
}

fn edited(mut files: Files, path: &str, change: impl FnOnce(&mut serde_json::Value)) -> Files {
    super::super::content::contentfixtures::edit(&mut files, path, change);
    files
}

/// `files` with its selection edited and the summary rebound to the edited selection's digest.
fn reselected(files: Files, change: impl FnOnce(&mut serde_json::Value)) -> Files {
    let mut files = edited(files, super::super::content::SELECTION_FILE, change);
    let selection_ref = super::super::digest(&files[super::super::content::SELECTION_FILE]);
    super::super::content::contentfixtures::edit(&mut files, "summary.json", |summary| {
        summary["selection_ref"] = selection_ref.into()
    });
    files
}

/// `node`'s readiness observation re-signed as `node_id` by `key` on the fixture binding, with its
/// admissions naming that key: self-consistent, so intake and import accept it.
fn reattested(mut files: Files, node: &str, (node_id, key): (&str, &iroh::SecretKey)) -> Files {
    let address = crate::live_reliability::intake::fixture::NODES
        .iter()
        .find(|(name, _)| *name == node)
        .expect("node")
        .1;
    let endpoint = crate::live_reliability::intake::fixture::endpoint(address);
    let binding = Site::fixture().binding;
    let (expected, verified) = crate::live_reliability::evidenceproof::tests::fixture_signed_by(
        crate::live_reliability::evidenceproof::tests::ProbeBinding {
            node_id,
            key,
            endpoint: &endpoint,
            source_binding_ref: &binding,
        },
    );
    let admission = serde_json::json!({"probe_public_key":expected.probe_public_key,"state":expected.state});
    let document = serde_json::json!({"schema":"molten.live-readiness-observation.v2","node":node,"node_id":node_id,
        "endpoint":endpoint,"setup_admission":admission,"admission":admission,"challenge":expected.challenge,
        "verified":verified});
    let path = format!("live-reliability/readiness/{node}.json");
    let bytes = serde_json::to_vec_pretty(&document).expect("readiness json");
    debug_assert!(!bytes.is_empty());
    debug_assert!(!endpoint.is_empty());
    files.insert(path, bytes);
    files
}

/// Every request of the replay re-signed by `key` after `change`, as a controller holding `key`
/// would sign it.
fn resigned(files: Files, key: &iroh::SecretKey, change: fn(&mut Request)) -> Files {
    edited(files, REPLAY, |transcript| {
        let steps = transcript["steps"].as_array_mut().expect("steps");
        for step in steps.iter_mut().filter(|step| !step["request"].is_null()) {
            let mut request: Request = serde_json::from_value(step["request"].clone()).expect("request");
            let authorization = request.authorization.take().expect("signed request");
            change(&mut request);
            let signed = crate::live_reliability::authority::sign_invocation(
                key,
                &authorization.client_scope_ref,
                &request,
                authorization.nonce,
                authorization.fence_term,
            );
            request.authorization = Some(signed.expect("re-signed request"));
            step["request"] = serde_json::to_value(&request).expect("request json");
        }
    })
}

// r[verify molten.fabric_consistency.production_evidence_keys]
#[test]
fn readiness_proofs_verify_only_under_the_declared_probe_key_and_expected_challenge() {
    assert!(judged("crash-and-restart", restart()).is_ok());
    let attacker = iroh::SecretKey::from_bytes(&[7; 32]);
    let forged = reattested(restart(), "node-b", ("node-b", &attacker));
    assert_eq!(judged("crash-and-restart", forged), Err(Issue::Readiness));
    let member = crate::live_reliability::intake::fixture::probe_key("node-b");
    let renamed = reattested(restart(), "node-b", ("node-x", &member));
    assert_eq!(judged("crash-and-restart", renamed), Err(Issue::Readiness));
    let resigned = reattested(restart(), "node-b", ("node-b", &member));
    assert!(judged("crash-and-restart", resigned).is_ok(), "the member's own key and identity");
    // The key comes from the declaration, never from the run: another declared key refuses it.
    let mut declaration = super::super::admission::contentselections::declaration_document(
        super::super::content::contentfixtures::ENVIRONMENT,
    );
    declaration["hosts"][1]["probe_public_key"] = attacker.public().to_string().into();
    assert_eq!(judged_against("crash-and-restart", restart(), &declaration), Err(Issue::Readiness));
}

// r[verify molten.fabric_consistency.production_evidence_keys]
#[test]
fn replay_requests_verify_only_under_the_declared_client_key() {
    assert!(judged("stale-epoch-fencing", replay()).is_ok());
    let attacker = iroh::SecretKey::from_bytes(&[8; 32]);
    let forged = resigned(replay(), &attacker, |_| {});
    assert_eq!(judged("stale-epoch-fencing", forged), Err(Issue::RequestSignature));
    let unsigned = edited(replay(), REPLAY, |transcript| {
        transcript["steps"][3]["request"]["authorization"]["signature"] = serde_json::json!(vec![1; 64]);
    });
    assert_eq!(judged("stale-epoch-fencing", unsigned), Err(Issue::RequestSignature));
    let client = super::super::admission::contentselections::client_key();
    let elsewhere = resigned(replay(), &client, |request| request.run_id = "another-cohort".into());
    assert_eq!(judged("stale-epoch-fencing", elsewhere), Err(Issue::RequestSignature));
    let mut declaration = super::super::admission::contentselections::declaration_document(
        super::super::content::contentfixtures::ENVIRONMENT,
    );
    declaration["topology"]["controller_client_public_key"] = attacker.public().to_string().into();
    assert_eq!(judged_against("stale-epoch-fencing", replay(), &declaration), Err(Issue::RequestSignature));
}

/// The replay with an unsent capture attempt before its committed one, as the driver retains an
/// attempt it could get no fence term for, with `edit` applied to that attempt and the committed
/// capture's request.
fn unsent_capture(edit: fn(&mut serde_json::Value, &serde_json::Value)) -> Files {
    edited(replay(), REPLAY, |transcript| {
        let mut unsent = transcript["steps"][0].clone();
        unsent["at_ns"] = 5.into();
        unsent["request"] = serde_json::Value::Null;
        unsent["response"]["outcome"] = "fail".into();
        unsent["response"]["pre_effect_denial"] = true.into();
        unsent["response"]["diagnostic"] = "write-fence-term-unavailable".into();
        edit(&mut unsent, &transcript["steps"][0]["request"]);
        transcript["steps"].as_array_mut().expect("steps").insert(0, unsent);
    })
}

// r[verify molten.fabric_consistency.production_evidence_keys]
#[test]
fn an_unsent_failed_attempt_before_a_committed_capture_is_admitted() {
    assert!(judged("stale-epoch-fencing", unsent_capture(|_, _| {})).is_ok());
    let committed = unsent_capture(|attempt, _| {
        attempt["response"]["outcome"] = "ok".into();
        attempt["response"]["pre_effect_denial"] = false.into();
    });
    assert_eq!(judged("stale-epoch-fencing", committed), Err(Issue::Transcript));
    let elsewhere = unsent_capture(|attempt, _| attempt["response"]["run_id"] = "another-cohort".into());
    assert_eq!(judged("stale-epoch-fencing", elsewhere), Err(Issue::Transcript));
    // An attempt that was sent still needs its signature.
    let unsigned = unsent_capture(|attempt, request| {
        attempt["request"] = request.clone();
        drop(attempt["request"].as_object_mut().map(|request| request.remove("authorization")));
    });
    assert_eq!(judged("stale-epoch-fencing", unsigned), Err(Issue::RequestSignature));
}

// r[verify molten.fabric_consistency.production_evidence_content]
#[test]
fn replay_responses_must_answer_their_requests() {
    let misattributed = edited(replay(), REPLAY, |transcript| {
        transcript["steps"][4]["response"]["operation_id"] = "replay:Other:0".into();
    });
    assert_eq!(judged("stale-epoch-fencing", misattributed), Err(Issue::Transcript));
    let contradictory = edited(replay(), REPLAY, |transcript| {
        transcript["steps"][0]["response"]["pre_effect_denial"] = true.into();
    });
    assert_eq!(judged("stale-epoch-fencing", contradictory), Err(Issue::Transcript));
}

// r[verify molten.fabric_consistency.production_evidence_content]
#[test]
fn replay_final_reads_cover_exactly_the_endpoints_its_steps_addressed() {
    // The replay to the last survivor is dropped: every remaining replay is still denied.
    let unreplayed = edited(replay(), REPLAY, |transcript| {
        transcript["steps"].as_array_mut().expect("steps").remove(5);
    });
    assert_eq!(judged("stale-epoch-fencing", unreplayed), Err(Issue::Transcript));
    let unread = edited(replay(), REPLAY, |transcript| {
        transcript["after"]["reads"].as_array_mut().expect("reads").remove(2);
    });
    assert_eq!(judged("stale-epoch-fencing", unread), Err(Issue::Transcript));
}

// r[verify molten.fabric_consistency.production_evidence_content]
#[test]
fn runbook_actions_must_be_the_selected_plan_on_every_host_it_names() {
    let runbook = || super::super::content::contentfixtures::runbook("run-a", &Site::fixture());
    assert!(judged("operator-recovery", runbook()).is_ok());
    let one_member = edited(runbook(), "runbook-transcript.json", |transcript| {
        for step in transcript["steps"].as_array_mut().expect("steps") {
            step["executed"].as_array_mut().expect("executed").truncate(1);
        }
    });
    assert_eq!(judged("operator-recovery", one_member), Err(Issue::Transcript));
    let other_command = edited(runbook(), "runbook-transcript.json", |transcript| {
        transcript["steps"][1]["executed"][2]["command"] = "true".into();
    });
    assert_eq!(judged("operator-recovery", other_command), Err(Issue::Transcript));
    let unplanned = reselected(runbook(), |selection| {
        selection["scenario"]["steps"][0]["actions"][0]["host"] = "node-a".into();
    });
    assert_eq!(judged("operator-recovery", unplanned), Err(Issue::Transcript));
}

// r[verify molten.fabric_consistency.production_evidence_content]
#[test]
fn a_run_of_one_scenario_family_is_derived_from_its_bound_selection() {
    let membership = || super::super::content::contentfixtures::membership("run-a", &Site::fixture());
    let mixed = || {
        let mut files = membership();
        files.insert(REPLAY.into(), replay()[REPLAY].clone());
        files
    };
    assert!(judged("placement-and-membership", membership()).is_ok());
    assert_eq!(judged("placement-and-membership", mixed()), Err(Issue::ScenarioConflict));
    let relabelled = edited(mixed(), "summary.json", |summary| summary["scenario"] = "stale-epoch-replay".into());
    assert_eq!(judged("stale-epoch-fencing", relabelled), Err(Issue::SummaryScenario));
    let reselected_replay = reselected(mixed(), |selection| {
        selection["scenario"] = serde_json::json!({"kind":"stale-epoch-replay","member":"node-a"});
    });
    let reselected_replay =
        edited(reselected_replay, "summary.json", |summary| summary["scenario"] = "stale-epoch-replay".into());
    assert_eq!(judged("stale-epoch-fencing", reselected_replay), Err(Issue::ScenarioConflict));
    let workload_in_replay = {
        let mut files = replay();
        files.insert("import-inputs/fault.json".into(), restart()["import-inputs/fault.json"].clone());
        files
    };
    assert_eq!(judged("stale-epoch-fencing", workload_in_replay), Err(Issue::ScenarioConflict));
}

// r[verify molten.fabric_consistency.production_evidence_content]
#[test]
fn the_selection_must_be_the_summarys_and_select_the_declared_cohort() {
    let mut unselected = restart();
    unselected.remove(super::super::content::SELECTION_FILE);
    assert_eq!(judged("crash-and-restart", unselected), Err(Issue::RunContent));
    let unbound = edited(restart(), super::super::content::SELECTION_FILE, |selection| {
        selection["timing"]["probe_interval_ms"] = 500.into();
    });
    assert_eq!(judged("crash-and-restart", unbound), Err(Issue::Selection));
    let renamed = reselected(restart(), |selection| selection["hosts"][2]["node"] = "node-z".into());
    assert_eq!(judged("crash-and-restart", renamed), Err(Issue::Cohort));
    let refaulted =
        reselected(restart(), |selection| selection["scenario"]["fault"]["heal_deadline_ms"] = 3_000.into());
    assert_eq!(judged("crash-and-restart", refaulted), Err(Issue::Selection));
    let membership = super::super::content::contentfixtures::membership("run-a", &Site::fixture());
    let reprobed = reselected(membership, |selection| {
        selection["scenario"]["probes"][0]["expect"] = "cohort has no such".into();
    });
    assert_eq!(judged("placement-and-membership", reprobed), Err(Issue::Transcript));
}

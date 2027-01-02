//! Boot-cycle readiness re-admission through the dry-run cohort: each retained
//! `molten.live-readiness-observation.v2` states the setup and the post-recovery admission, and
//! intake bounds what may change between them.

type Mechanism = crate::live_reliability::fault::Mechanism;
type ProbeState = crate::live_reliability::authority::ProbeState;

fn reissued(state: &mut ProbeState) {
    state.grant_ref = super::super::admission::testsupport::reference("grant-after-boot");
    state.bootstrap_ref = super::super::admission::testsupport::reference("bootstrap-after-boot");
}

/// Answers readiness like [`super::admission::testsupport::readiness_hook`], except that `node`'s
/// admission read after its setup read, and its verified probe, carry the state `edit` derives, as
/// a member whose authority unit issued another grant at boot would report.
fn reissuing_hook(node: String, edit: fn(&mut ProbeState)) -> super::super::simulated::Hook {
    debug_assert!(!node.is_empty());
    let target_reads = std::sync::atomic::AtomicU32::new(0);
    Box::new(move |host, action| {
        let is_target = host.node == node;
        let is_reissued = match action {
            super::super::actions::Action::ReadinessAdmission => {
                is_target && target_reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 0
            }
            super::super::actions::Action::VerifyReadiness { .. } => is_target,
            _ => return None,
        };
        let (expected, verified) = if is_reissued {
            crate::live_reliability::evidenceproof::tests::fixture_with(&host.endpoint, edit)
        } else {
            crate::live_reliability::evidenceproof::tests::fixture(&host.endpoint)
        };
        let document = match action {
            super::super::actions::Action::ReadinessAdmission => {
                serde_json::json!({"probe_public_key":expected.probe_public_key,"state":expected.state})
            }
            _ => serde_json::to_value(&verified).expect("verified"),
        };
        let rendered = document.to_string();
        debug_assert!(!rendered.is_empty());
        Some(super::super::simulated::output(0, super::super::simulated::CommandStreams {
            stdout: &rendered,
            stderr: "",
        }))
    })
}

fn admitted(mechanism: Mechanism) -> super::super::config::Admitted {
    super::super::admission::testsupport::admitted(super::super::execution::drivertests::workload(
        super::super::admission::testsupport::fault(mechanism, 60_000),
    ))
}

fn reboot(address: &str) -> Mechanism {
    Mechanism::VmReboot {
        endpoint: super::super::admission::testsupport::endpoint(address),
        down_ms: 500,
    }
}

fn drive(
    admitted: &super::super::config::Admitted,
    hook: super::super::simulated::Hook,
) -> super::super::driver::Outcome {
    super::super::execution::drivertests::drive(admitted, Some(hook)).0.expect("driver completes")
}

/// Intake alone, with the operator inputs the CLI supplies.
fn convert(
    admitted: &super::super::config::Admitted,
    outcome: &super::super::driver::Outcome,
) -> Result<crate::live_reliability::intake::Conversion, crate::live_reliability::intake::Issue> {
    let operator = crate::live_reliability::intake::Operator {
        fault: outcome.fault.clone(),
        checker: admitted.config.checker.clone(),
        reference_checker: None,
        identities: admitted.config.identities.clone(),
    };
    crate::live_reliability::intake::convert(&outcome.campaign, &operator)
}

fn observation(outcome: &super::super::driver::Outcome, node: &str) -> serde_json::Value {
    serde_json::from_slice(&outcome.campaign.readiness[node]).expect("readiness observation")
}

fn rewrite(outcome: &mut super::super::driver::Outcome, node: &str, edit: impl FnOnce(&mut serde_json::Value)) {
    let mut document = observation(outcome, node);
    edit(&mut document);
    outcome
        .campaign
        .readiness
        .insert(node.to_owned(), serde_json::to_vec_pretty(&document).expect("json"));
}

fn copy(outcome: &super::super::driver::Outcome) -> super::super::driver::Outcome {
    super::super::driver::Outcome {
        campaign: outcome.campaign.clone(),
        fault: outcome.fault.clone(),
        verdict: outcome.verdict.clone(),
        issues: outcome.issues.clone(),
    }
}

// r[verify molten.testing.live_cohort_boot_cycle_readiness]
#[test]
fn vm_reboot_whose_target_reissues_its_grant_imports() {
    let target = super::super::admission::testsupport::node("172.16.1.10");
    let admitted = admitted(reboot("172.16.1.10"));
    let outcome = drive(&admitted, reissuing_hook(target.clone(), reissued));
    assert_eq!(outcome.issues, Vec::<String>::new());
    let restarted = observation(&outcome, &target);
    assert_eq!(restarted["schema"], "molten.live-readiness-observation.v2");
    let grant = |admission: &str| restarted[admission]["state"]["grant_ref"].clone();
    assert_ne!(grant("setup_admission"), grant("admission"), "the reboot reissued the grant");
    assert_eq!(restarted["verified"]["grant_ref"], grant("admission"));
    for untouched in ["172.16.0.10", "172.16.2.10"].map(super::super::admission::testsupport::node) {
        let document = observation(&outcome, &untouched);
        assert_eq!(document["setup_admission"], document["admission"], "{untouched}");
    }
    let receipt = super::super::execution::drivertests::import(&admitted, &outcome).expect("imported campaign");
    assert_eq!(receipt.status, "bounded-valid");
}

// r[verify molten.testing.live_cohort_boot_cycle_readiness]
#[test]
fn a_restarted_member_that_changed_more_than_its_grant_is_denied() {
    let target = super::super::admission::testsupport::node("172.16.1.10");
    let admitted = admitted(reboot("172.16.1.10"));
    let edits: [fn(&mut ProbeState); 5] = [
        |state| {
            reissued(state);
            state.group_ref = super::super::admission::testsupport::reference("another-group");
        },
        |state| {
            reissued(state);
            state.membership_ref = super::super::admission::testsupport::reference("another-membership");
        },
        |state| {
            reissued(state);
            state.generation += 1;
        },
        |state| {
            reissued(state);
            state.transport_session_ref = super::super::admission::testsupport::reference("another-session");
        },
        |state| {
            reissued(state);
            state.ready = false;
        },
    ];
    for edit in edits {
        let outcome = drive(&admitted, reissuing_hook(target.clone(), edit));
        assert_eq!(convert(&admitted, &outcome).err(), Some(crate::live_reliability::intake::Issue::Recovery));
        assert_eq!(
            super::super::execution::drivertests::import(&admitted, &outcome).err(),
            Some("Recovery".to_owned())
        );
    }
    let mut outcome = drive(&admitted, reissuing_hook(target.clone(), reissued));
    assert!(convert(&admitted, &outcome).is_ok(), "the reissued grant alone converts");
    let other_key = iroh::SecretKey::from_bytes(&[92; 32]).public().to_string();
    rewrite(&mut outcome, &target, |document| document["admission"]["probe_public_key"] = other_key.into());
    assert_eq!(convert(&admitted, &outcome).err(), Some(crate::live_reliability::intake::Issue::Recovery));
}

// r[verify molten.testing.live_cohort_boot_cycle_readiness]
#[test]
fn a_reissued_grant_without_a_boot_cycle_of_that_member_is_denied() {
    let (expected, verified) = crate::live_reliability::evidenceproof::tests::fixture_with(
        &super::super::admission::testsupport::endpoint("172.16.0.10"),
        reissued,
    );
    let admission = serde_json::json!({"probe_public_key":expected.probe_public_key,"state":expected.state});
    let verified = serde_json::to_value(&verified).expect("verified");
    let reissue = |document: &mut serde_json::Value| {
        document["admission"] = admission.clone();
        document["verified"] = verified.clone();
    };
    let restart = admitted(Mechanism::ProcessRestart {
        endpoint: super::super::admission::testsupport::endpoint("172.16.0.10"),
        down_ms: 500,
        snapshot_catch_up: false,
    });
    let mut outcome = drive(&restart, super::super::admission::testsupport::readiness_hook());
    assert!(convert(&restart, &outcome).is_ok(), "the unedited process restart converts");
    rewrite(&mut outcome, &super::super::admission::testsupport::node("172.16.0.10"), reissue);
    assert_eq!(convert(&restart, &outcome).err(), Some(crate::live_reliability::intake::Issue::Recovery));
    // A VM reboot of another member does not admit this member's reissued grant either.
    let other = admitted(reboot("172.16.1.10"));
    let mut outcome = drive(&other, super::super::admission::testsupport::readiness_hook());
    rewrite(&mut outcome, &super::super::admission::testsupport::node("172.16.0.10"), reissue);
    assert_eq!(convert(&other, &outcome).err(), Some(crate::live_reliability::intake::Issue::Recovery));
}

// r[verify molten.testing.live_cohort_boot_cycle_readiness]
#[test]
fn a_v1_readiness_observation_is_refused() {
    let admitted = admitted(Mechanism::NoFault);
    let outcome = drive(&admitted, super::super::admission::testsupport::readiness_hook());
    assert!(convert(&admitted, &outcome).is_ok(), "the v2 campaign converts");
    let node = super::super::admission::testsupport::node("172.16.2.10");
    let mut v1 = copy(&outcome);
    rewrite(&mut v1, &node, |document| {
        document["schema"] = "molten.live-readiness-observation.v1".into();
        document.as_object_mut().expect("object").remove("setup_admission");
    });
    assert_eq!(convert(&admitted, &v1).err(), Some(crate::live_reliability::intake::Issue::Malformed));
    let mut relabelled = copy(&outcome);
    rewrite(&mut relabelled, &node, |document| {
        document["schema"] = "molten.live-readiness-observation.v1".into();
    });
    assert_eq!(convert(&admitted, &relabelled).err(), Some(crate::live_reliability::intake::Issue::Readiness));
}

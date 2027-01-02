//! Dry runs of the stale-epoch replay, membership-probe, runbook and soak phases, and the
//! admission of their transcripts.

fn session_run<T>(
    admitted: &super::super::config::Admitted,
    hook: Option<super::super::simulated::Hook>,
    phase: impl FnOnce(&super::super::effects::Session<'_>) -> T,
) -> T {
    let cohort = super::super::simulated::Cohort::new(&admitted.config, hook);
    let checker = super::super::admission::testsupport::ValidChecker;
    let ports = super::super::ports::Bindings {
        remote: &cohort,
        client: &cohort,
        clock: &cohort,
        checker: &checker,
    };
    phase(&super::super::effects::Session::new(admitted, ports))
}

fn endpoints() -> std::collections::BTreeSet<String> {
    super::super::admission::testsupport::endpoints().into_iter().collect()
}

/// Operator scripts exit with `exit` and print `text`; the model answers everything else.
fn scripts(exit: i32, text: &'static str) -> super::super::simulated::Hook {
    Box::new(move |_, action| {
        matches!(action, super::super::actions::Action::Script { .. }).then(|| {
            super::super::simulated::output(exit, super::super::simulated::CommandStreams {
                stdout: "",
                stderr: text,
            })
        })
    })
}

// r[verify molten.testing.live_cohort_campaign]
#[test]
fn captured_write_replays_are_denied_after_failover_and_restart_while_resigned_retries_commit() {
    let member = super::super::admission::testsupport::node("172.16.0.10");
    let admitted =
        super::super::admission::testsupport::admitted(super::super::config::Scenario::StaleEpochReplay { member });
    let transcript = session_run(&admitted, None, super::super::replay::run).expect("replay phase");
    assert_eq!(super::super::replay::validate(&transcript, &endpoints()), Ok(()));
    let tampered = |kind: super::super::replay::Kind, change: &dyn Fn(&mut super::super::replay::Step)| {
        let mut copy = transcript.clone();
        copy.steps.iter_mut().filter(|step| step.kind == kind).for_each(change);
        super::super::replay::validate(&copy, &endpoints())
    };
    let accepted = |step: &mut super::super::replay::Step| {
        if let Some(response) = step.response.as_mut() {
            (response.outcome, response.pre_effect_denial) = (crate::live_reliability::protocol::Outcome::Ok, false);
        }
    };
    assert!(tampered(super::super::replay::Kind::FailoverReplay, &accepted).is_err());
    // A follower's routing denial judged nothing, so it is no fenced replay.
    let routed = |step: &mut super::super::replay::Step| {
        if let Some(response) = step.response.as_mut() {
            response.diagnostic = Some(crate::live_reliability::protocol::LEADER_UNREACHABLE.into());
        }
    };
    assert!(tampered(super::super::replay::Kind::FailoverReplay, &routed).is_err());
    let resigned = |step: &mut super::super::replay::Step| {
        if let Some(authorization) = step.request.as_mut().and_then(|request| request.authorization.as_mut()) {
            authorization.nonce = [7; 32];
        }
    };
    assert!(tampered(super::super::replay::Kind::RestartReplay, &resigned).is_err());
    let same_term = |step: &mut super::super::replay::Step| {
        if let Some(authorization) = step.request.as_mut().and_then(|request| request.authorization.as_mut()) {
            authorization.fence_term = 1;
        }
    };
    assert!(tampered(super::super::replay::Kind::FailoverRetry, &same_term).is_err());
    let mut unordered = transcript.clone();
    unordered.steps.reverse();
    assert!(super::super::replay::validate(&unordered, &endpoints()).is_err());
}

fn probes() -> Vec<super::super::membership::Probe> {
    let [a, b] = ["172.16.0.10", "172.16.1.10"].map(super::super::admission::testsupport::node);
    let probe = |id: &str, kind, host: &str, target: Option<&str>, script: Option<&str>, expect: &str| {
        super::super::membership::Probe {
            id: id.into(),
            kind,
            host: host.into(),
            target: target.map(str::to_owned),
            script: script.map(str::to_owned),
            expect: expect.into(),
        }
    };
    let result = vec![
        probe(
            "non-member",
            super::super::membership::Kind::NonMemberGrant,
            &a,
            None,
            Some("molten reliability live-authority"),
            "cohort has no such member",
        ),
        probe(
            "substituted",
            super::super::membership::Kind::SubstitutedMembership,
            &b,
            None,
            Some("molten reliability service init"),
            "cohort has no such member",
        ),
        probe(
            "foreign",
            super::super::membership::Kind::ForeignTeardown,
            &a,
            Some(&b),
            None,
            "teardown-outside-local-endpoint",
        ),
    ];
    debug_assert_ne!(a, b);
    debug_assert_eq!(result.len(), 3);
    result
}

// r[verify molten.testing.live_cohort_campaign]
#[test]
fn membership_probes_must_all_be_denied_and_leave_the_cohort_serving() {
    let admitted = super::super::admission::testsupport::admitted(super::super::config::Scenario::MembershipProbes {
        probes: probes(),
    });
    let denied =
        session_run(&admitted, Some(scripts(1, "error: cohort has no such member")), super::super::membership::run);
    let transcript = denied.expect("membership phase");
    assert_eq!(super::super::membership::validate(&transcript, &endpoints()), Ok(()));
    let accepted =
        session_run(&admitted, Some(scripts(0, "error: cohort has no such member")), super::super::membership::run);
    assert!(super::super::membership::validate(&accepted.expect("membership phase"), &endpoints()).is_err());
    let other = session_run(&admitted, Some(scripts(1, "permission denied")), super::super::membership::run);
    assert!(super::super::membership::validate(&other.expect("membership phase"), &endpoints()).is_err());
    let mut incomplete = probes();
    incomplete.pop();
    let scenario = super::super::config::Scenario::MembershipProbes { probes: incomplete };
    assert!(super::super::config::admit(super::super::admission::testsupport::config(scenario)).is_err());
    let mut self_teardown = probes();
    self_teardown[2].target = Some(self_teardown[2].host.clone());
    let scenario = super::super::config::Scenario::MembershipProbes { probes: self_teardown };
    assert!(super::super::config::admit(super::super::admission::testsupport::config(scenario)).is_err());
}

fn steps() -> Vec<super::super::runbook::Step> {
    let step = |id: &str, kind, scripts: &[&str]| super::super::runbook::Step {
        id: id.into(),
        kind,
        actions: scripts
            .iter()
            .map(|script| super::super::runbook::StepAction {
                host: super::super::runbook::ALL_HOSTS.into(),
                script: (*script).into(),
            })
            .collect(),
    };
    let result = vec![
        step("cold", super::super::runbook::Kind::ColdRestart, &[
            "systemctl stop molten-coordination.service",
            "systemctl start molten-coordination.service",
        ]),
        step("renew", super::super::runbook::Kind::GrantRenewal, &[
            "systemctl start molten-coordination-renew.service",
        ]),
        step("rollback", super::super::runbook::Kind::Rollback, &[
            "/nix/var/nix/profiles/system-1-link/bin/switch-to-configuration switch",
        ]),
        step("forward", super::super::runbook::Kind::RollForward, &[
            "/nix/var/nix/profiles/system/bin/switch-to-configuration switch",
        ]),
    ];
    debug_assert_eq!(result.len(), 4);
    debug_assert!(result.iter().all(|item| !item.actions.is_empty()));
    result
}

// r[verify molten.testing.live_cohort_campaign]
#[test]
fn runbook_steps_must_all_succeed_and_be_followed_by_a_serving_cohort() {
    let admitted = super::super::admission::testsupport::admitted(super::super::config::Scenario::OperatorRecovery {
        steps: steps(),
    });
    let recorded = session_run(&admitted, Some(scripts(0, "")), super::super::runbook::run).expect("runbook phase");
    assert_eq!(super::super::runbook::validate(&recorded, &endpoints()), Ok(()));
    let failed = session_run(&admitted, Some(scripts(1, "activation failed")), super::super::runbook::run)
        .expect("runbook phase");
    assert!(super::super::runbook::validate(&failed, &endpoints()).is_err_and(|d| d.0.ends_with("-action-failed")));
    let mut missing = steps();
    missing.retain(|step| step.kind != super::super::runbook::Kind::RollForward);
    let scenario = super::super::config::Scenario::OperatorRecovery { steps: missing };
    assert!(super::super::config::admit(super::super::admission::testsupport::config(scenario)).is_err());
}

fn soak() -> super::super::config::Scenario {
    let hosts = super::super::admission::testsupport::GUESTS
        .iter()
        .map(|(address, ..)| super::super::admission::testsupport::node(address))
        .collect();
    let declared = super::super::soak::Declared {
        hosts,
        duration_ms: 2_000,
        interval_ms: 1_000,
        max_gap_ms: 1_500,
        redb_max_bytes: 2_097_152,
    };
    super::super::config::Scenario::ResourceSoak {
        declared,
        redb: "/var/lib/molten/coordination/registry.redb".into(),
    }
}

// r[verify molten.testing.live_cohort_campaign]
#[test]
fn resource_soak_samples_every_guest_and_refuses_an_unbounded_unit() {
    let admitted = super::super::admission::testsupport::admitted(soak());
    let sampled = session_run(&admitted, None, super::super::sampler::run).expect("soak phase");
    assert_eq!(sampled.issue, None);
    assert!(sampled.report.is_some());
    assert!(sampled.samples.len() >= 9, "{}", sampled.samples.len());
    let unbounded: super::super::simulated::Hook =
        Box::new(|_, action| {
            matches!(action, super::super::actions::Action::Sample { .. }).then(|| {
            let show = "MainPID=7\nNRestarts=0\nActiveState=active\nMemoryCurrent=1\nMemoryPeak=1\nMemoryMax=infinity\n\
                        TasksCurrent=1\nTasksMax=512\nCPUUsageNSec=1\nLimitNOFILE=4096\nFds=8\nRedbBytes=8\n";
            super::super::simulated::output(0, super::super::simulated::CommandStreams { stdout: show, stderr: "" })
        })
        });
    let refused = session_run(&admitted, Some(unbounded), super::super::sampler::run).expect("soak phase");
    assert!(refused.report.is_none());
    assert!(refused.issue.is_some());
}

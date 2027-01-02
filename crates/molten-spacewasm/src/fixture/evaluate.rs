use super::*;

pub(super) fn assess(report: &mut Report, expected: &Expectation) {
    if !matches_expected(report, expected) {
        report.blockers.push("terminal outcome does not match exact fixture expectation".into());
    }
    if let Some(observation) = &report.observation {
        let is_output_match = match (&expected.output, &observation.output) {
            (ExpectedOutput::Absent, crate::receipt::Output::Absent) => true,
            (ExpectedOutput::Canonical(left), crate::receipt::Output::Canonical(right))
            | (ExpectedOutput::Rejected(left), crate::receipt::Output::Rejected { bytes: right, .. }) => left == right,
            _ => false,
        };
        if !is_output_match || observation.validate().is_err() {
            report.blockers.push("exact typed output or actual terminal state mismatched".into());
        }
        if observation.hostcalls != expected.hostcalls {
            report.blockers.push("hostcall transcript differs from exact expectation".into());
        }
        if let Err(error) = super::ledger::terminal_evidence(report, observation) {
            report.blockers.push(error);
        }
    } else {
        report.blockers.push("actual terminal observation absent".into());
    }
    if expected.scenario == Scenario::StaleGeneration && !report.stale_generation_observed {
        report.blockers.push("changed actor generation was not observed in supplied live admission".into());
    }
    if matches!(expected.scenario, Scenario::HostTrap { .. } | Scenario::HostUncertain { .. })
        && report.host_dispatches == 0
    {
        report.blockers.push("host failure expected but supplied HostPort was never dispatched".into());
    }
    if expected.scenario == Scenario::HostPause && report.host_pauses == 0 {
        report.blockers.push("host pause was not observed".into());
    }
    if !report.cleanup {
        report
            .blockers
            .push("NASA context remained active or retained allocated bytes after cleanup".into());
    }
    report.passed = report.blockers.is_empty();
    debug_assert_eq!(report.passed, report.blockers.is_empty());
    debug_assert!(report.cleanup || !report.passed);
}

fn matches_expected(report: &Report, expected: &Expectation) -> bool {
    match &expected.scenario {
        Scenario::StaleGeneration => {
            return matches!(
                &report.outcome,
                Outcome::Failed(crate::continuation::Failure::Denied(reason)) if reason == "stale continuation"
            );
        }
        Scenario::HostTrap { reason } => {
            return matches!(
                &report.outcome,
                Outcome::Failed(crate::continuation::Failure::Trap(actual)) if actual == reason
            );
        }
        Scenario::HostUncertain { reason } => {
            return matches!(
                &report.outcome,
                Outcome::Failed(crate::continuation::Failure::Uncertain(actual)) if actual == reason
            );
        }
        Scenario::Cancel { reason, .. } => {
            return matches!(
                &report.outcome,
                Outcome::Failed(crate::continuation::Failure::Cancelled(actual)) if actual == reason
            );
        }
        Scenario::HostPause | Scenario::Standard => {}
    }
    debug_assert!(matches!(expected.scenario, Scenario::HostPause | Scenario::Standard));
    debug_assert!(!report.name.is_empty());
    match report.name.as_str() {
        "molten-abi-roundtrip" | "molten-abi-hostcall" => report.outcome == Outcome::Finished,
        "molten-abi-invalid-pointer" => matches!(report.outcome, Outcome::Failed(crate::continuation::Failure::Memory)),
        "molten-abi-invalid-output" => {
            matches!(report.outcome, Outcome::Failed(crate::continuation::Failure::InvalidOutput))
        }
        "molten-abi-stack-limit" => matches!(&report.outcome, Outcome::Failed(crate::continuation::Failure::Stack)),
        "molten-abi-trap" => matches!(
            &report.outcome,
            Outcome::Failed(crate::continuation::Failure::Trap(reason)) if reason == "unreachable"
        ),
        "molten-abi-out-of-fuel" => matches!(report.outcome, Outcome::Failed(crate::continuation::Failure::TotalFuel)),
        _ => false,
    }
}

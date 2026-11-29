//! Replay class: an original boot, or a snapshot-backed replay whose producer verdict agrees with
//! every fact the signed replay bundle binds.

pub const BOOT_CLASS: &str = "not-replayed";
pub const REPRODUCED: &str = "snapshot_backed_reproduced";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(super) struct ClassFacts {
    pub class: String,
    pub original_execution_ref: Option<String>,
    pub observations_compared: Option<u64>,
    pub scheduler_refs_equal: Option<bool>,
    pub non_claims: Vec<String>,
}

// r[impl molten.testing.chaoscontrol_smr_evidence]
pub(super) fn classify(
    expected: &super::ExpectedGuestExecution,
    retained: &super::RetainedRun,
    history: &chaoscontrol_smr::HistoryReport,
    verdict: Option<&str>,
) -> Result<ClassFacts, super::ImportIssue> {
    let run = retained.config;
    match (&expected.replay, verdict) {
        (super::ExpectedReplay::NotReplayed, None) if run.origin == "boot" && run.replay_of.is_none() => {
            Ok(ClassFacts {
                class: BOOT_CLASS.into(),
                original_execution_ref: None,
                observations_compared: None,
                scheduler_refs_equal: None,
                non_claims: Vec::new(),
            })
        }
        (
            super::ExpectedReplay::SnapshotBacked {
                original_execution_ref,
                replay_class,
            },
            Some(text),
        ) => {
            let verdict: super::ReplayVerdict =
                super::super::admission::decode_bounded(text.as_bytes(), super::MAX_GUEST_MEMBER_BYTES)?;
            snapshot_backed((original_execution_ref, replay_class), retained, history, &verdict)?;
            Ok(ClassFacts {
                class: verdict.comparison.replay_class,
                original_execution_ref: Some(verdict.original_execution_ref),
                observations_compared: Some(verdict.comparison.observations_compared),
                scheduler_refs_equal: Some(verdict.comparison.scheduler_refs_equal),
                non_claims: verdict.non_claims,
            })
        }
        _ => Err(super::ImportIssue::Replay),
    }
}

fn snapshot_backed(
    (original_execution_ref, replay_class): (&str, &str),
    retained: &super::RetainedRun,
    history: &chaoscontrol_smr::HistoryReport,
    verdict: &super::ReplayVerdict,
) -> Result<(), super::ImportIssue> {
    let (run, bundle) = (retained.config, retained.bundle);
    let observations = u64::try_from(retained.records.len()).map_err(|_| super::ImportIssue::Bounds)?;
    let replayed = super::ReplayOutcome::Verdict {
        verdict: bundle.verdict.clone(),
        violations: history
            .violations
            .iter()
            .map(|violation| super::ViolationKey {
                class: violation.class.clone(),
                replica_id: violation.replica_id.clone(),
            })
            .collect(),
    };
    if verdict.schema != super::REPLAY_VERDICT_SCHEMA
        || run.origin != "setup-snapshot"
        || run.replay_of.as_deref() != Some(original_execution_ref)
        || verdict.original_execution_ref != original_execution_ref
        || verdict.replay_execution_ref != bundle.execution_ref
        || run.setup_snapshot.as_ref() != Some(&verdict.setup_snapshot)
        || verdict.comparison.replay_class != replay_class
        || !same_outcome(&verdict.replay_outcome, &replayed)
        || super::REPLAY_NON_CLAIMS.iter().any(|claim| !verdict.non_claims.iter().any(|value| value == claim))
    {
        return Err(super::ImportIssue::Replay);
    }
    let is_reproduced = verdict.comparison.first_divergence.is_none()
        && verdict.comparison.observations_compared == observations
        && same_outcome(&verdict.original_outcome, &replayed);
    if replay_class == REPRODUCED && !is_reproduced {
        return Err(super::ImportIssue::Replay);
    }
    Ok(())
}

/// Producer outcomes carry violation keys as a set; compare them as sets.
fn same_outcome(left: &super::ReplayOutcome, right: &super::ReplayOutcome) -> bool {
    match (left, right) {
        (
            super::ReplayOutcome::Verdict {
                verdict: left_verdict,
                violations: left_keys,
            },
            super::ReplayOutcome::Verdict {
                verdict: right_verdict,
                violations: right_keys,
            },
        ) => left_verdict == right_verdict && covers(left_keys, right_keys) && covers(right_keys, left_keys),
        _ => false,
    }
}

fn covers(outer: &[super::ViolationKey], inner: &[super::ViolationKey]) -> bool {
    inner.iter().all(|key| outer.contains(key))
}

/// The class recorded for a verified safety verdict.
pub(super) fn status(verdict: &chaoscontrol_smr::SafetyVerdict) -> &'static str {
    match verdict {
        chaoscontrol_smr::SafetyVerdict::Pass => "guest-execution-pass",
        chaoscontrol_smr::SafetyVerdict::Fail => "guest-execution-fail",
    }
}

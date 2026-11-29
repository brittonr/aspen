//! Replay class: an original boot, or a snapshot-backed replay whose producer verdict follows
//! ChaosControl's class rules (`cohort_replay::compare_replay` at `2fc7bb08`) and agrees with each
//! fact the signed replay bundle binds. The signed bundle binds the replay's observations, drains
//! and outcome, never the original run's; an original outcome is checked only where its class
//! requires it to equal the replay's or a divergence names it.

pub const BOOT_CLASS: &str = "not-replayed";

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
        (super::ExpectedReplay::NotReplayed {}, None) if run.origin == "boot" && run.replay_of.is_none() => {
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
            // An unknown replay class, like any malformed verdict, is a replay denial.
            let verdict: super::ReplayVerdict =
                super::super::admission::decode_bounded(text.as_bytes(), super::MAX_GUEST_MEMBER_BYTES).map_err(
                    |issue| match issue {
                        super::ImportIssue::Decode => super::ImportIssue::Replay,
                        other => other,
                    },
                )?;
            snapshot_backed((original_execution_ref, *replay_class), retained, history, &verdict)?;
            Ok(ClassFacts {
                class: verdict.comparison.replay_class.as_str().into(),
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
    (original_execution_ref, replay_class): (&str, super::ReplayClass),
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
        || !is_class_bound(replay_class, verdict, observations, &replayed)
    {
        return Err(super::ImportIssue::Replay);
    }
    Ok(())
}

/// ChaosControl's class rules over the signed replay: a reproduced finding re-derives a failing
/// run, `no_bug_found` re-derives a passing one, and a non-reproduction names a divergence the
/// signed replay bears out. `compare_replay` emits no other class for a cohort replay.
fn is_class_bound(
    replay_class: super::ReplayClass,
    verdict: &super::ReplayVerdict,
    observations: u64,
    replayed: &super::ReplayOutcome,
) -> bool {
    let is_same_run = verdict.comparison.first_divergence.is_none()
        && verdict.comparison.observations_compared == observations
        && same_outcome(&verdict.original_outcome, replayed);
    match replay_class {
        super::ReplayClass::SnapshotBackedReproduced => {
            is_same_run && is_verdict(replayed, chaoscontrol_smr::SafetyVerdict::Fail)
        }
        super::ReplayClass::NoBugFound => is_same_run && is_verdict(replayed, chaoscontrol_smr::SafetyVerdict::Pass),
        super::ReplayClass::SnapshotBackedNotReproduced => is_divergence_bound(verdict, observations, replayed),
        super::ReplayClass::ScheduleOnlyReplayGap
        | super::ReplayClass::MissingSnapshotRef
        | super::ReplayClass::MissingSnapshotArtifact
        | super::ReplayClass::InvalidSnapshotDigest
        | super::ReplayClass::ReplayError => false,
    }
}

fn is_verdict(outcome: &super::ReplayOutcome, expected: chaoscontrol_smr::SafetyVerdict) -> bool {
    matches!(outcome, super::ReplayOutcome::Verdict { verdict, .. } if *verdict == expected)
}

/// The first divergence `compare_replay` reports, in its order: observations, drains, outcome.
enum Divergence {
    Observation { index: u64 },
    Count { retained: u64, replayed: u64 },
    Drains,
    Outcome,
}

fn divergence(text: &str) -> Option<Divergence> {
    if let Some(counts) = text.strip_prefix("observation count: retained ") {
        let (retained, replayed) = counts.split_once(" replayed ")?;
        return Some(Divergence::Count {
            retained: retained.parse().ok()?,
            replayed: replayed.parse().ok()?,
        });
    }
    if let Some(rest) = text.strip_prefix("observation ") {
        let (index, _) = rest.split_once(": ")?;
        return Some(Divergence::Observation {
            index: index.parse().ok()?,
        });
    }
    match text {
        "producer drains differ" => Some(Divergence::Drains),
        _ => text.starts_with("outcome: ").then_some(Divergence::Outcome),
    }
}

/// A non-reproduction must name a divergence consistent with the signed replay: the replayed
/// observation count, and for an outcome divergence an original outcome that differs from it.
fn is_divergence_bound(verdict: &super::ReplayVerdict, observations: u64, replayed: &super::ReplayOutcome) -> bool {
    let compared = verdict.comparison.observations_compared;
    match verdict.comparison.first_divergence.as_deref().and_then(divergence) {
        Some(Divergence::Observation { index }) => index < compared && compared <= observations,
        Some(Divergence::Count {
            retained,
            replayed: count,
        }) => count == observations && retained != count && compared == retained.min(count),
        Some(Divergence::Drains) => compared == observations,
        Some(Divergence::Outcome) => compared == observations && !same_outcome(&verdict.original_outcome, replayed),
        None => false,
    }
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

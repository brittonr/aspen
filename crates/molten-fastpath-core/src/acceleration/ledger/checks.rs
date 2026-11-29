//! Offline validation of evidence records, one issue family per payload.

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EvidenceIssue {
    /// An admission record names another admission, or a non-admission record names none.
    AdmissionLink,
    /// The admission outcome disagrees with its reasons.
    AdmissionInconsistent,
    AggregateInconsistent,
    /// A benchmark decision lacks the base or acceleration-disabled baseline arm.
    BaselineMissing,
    /// A benefit verdict without a measured acceleration arm.
    AccelerationArmMissing,
    CommitCountOutOfRange,
    CommitRangeInverted,
    DuplicateRecoveredOperation,
    EmptyField(&'static str),
    EmptyTally,
    EpochRegressed,
    LatencyInverted,
    /// The recovery marker's base log index cannot follow every recovered command.
    MarkerPrecedesRecoveredSet,
    NonClaimMissing,
    RecoverySetUnbounded,
    ResourceOverEnvelope,
    /// A rollback that does not leave the acceleration disabled.
    RollbackEnables,
    ViewNotAhead,
    WindowInverted,
    ZeroCount,
    ZeroEpoch,
}

impl core::fmt::Display for EvidenceIssue {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let code = match self {
            Self::EmptyField(field) => return write!(formatter, "empty-field:{field}"),
            Self::AccelerationArmMissing => "acceleration-arm-missing",
            Self::AdmissionInconsistent => "admission-inconsistent",
            Self::AdmissionLink => "admission-link",
            Self::AggregateInconsistent => "aggregate-inconsistent",
            Self::BaselineMissing => "baseline-missing",
            Self::CommitCountOutOfRange => "commit-count-out-of-range",
            Self::CommitRangeInverted => "commit-range-inverted",
            Self::DuplicateRecoveredOperation => "duplicate-recovered-operation",
            Self::EmptyTally => "empty-tally",
            Self::EpochRegressed => "epoch-regressed",
            Self::LatencyInverted => "latency-inverted",
            Self::MarkerPrecedesRecoveredSet => "marker-precedes-recovered-set",
            Self::NonClaimMissing => "non-claim-missing",
            Self::RecoverySetUnbounded => "recovery-set-unbounded",
            Self::ResourceOverEnvelope => "resource-over-envelope",
            Self::RollbackEnables => "rollback-enables",
            Self::ViewNotAhead => "view-not-ahead",
            Self::WindowInverted => "window-inverted",
            Self::ZeroCount => "zero-count",
            Self::ZeroEpoch => "zero-epoch",
        };
        formatter.write_str(code)
    }
}

impl core::error::Error for EvidenceIssue {}

impl super::EvidenceRecord {
    /// Every issue of the record against the descriptor's resource envelope, sorted and unique.
    // r[impl molten.consensus.fast_path_acceleration.evidence]
    // r[impl molten.consensus.fast_path_acceleration.nonclaims]
    pub fn validate(
        &self,
        resources: &crate::acceleration::blueprint::ResourceEnvelope,
    ) -> alloc::vec::Vec<EvidenceIssue> {
        let mut issues: alloc::vec::Vec<EvidenceIssue> = scope_issues(&self.scope).collect();
        let is_linked = self.admission_ref.as_deref().is_some_and(|value| !value.trim().is_empty());
        let is_link_wrong = match self.payload {
            super::EvidencePayload::Admission(_) => self.admission_ref.is_some(),
            _ => !is_linked,
        };
        let is_missing_non_claim = crate::acceleration::blueprint::required_non_claims()
            .iter()
            .any(|required| !self.non_claims.contains(*required));
        issues.extend(is_link_wrong.then_some(EvidenceIssue::AdmissionLink));
        issues.extend(is_missing_non_claim.then_some(EvidenceIssue::NonClaimMissing));
        issues.extend(payload_issues(&self.payload, resources));
        issues.sort();
        issues.dedup();
        issues
    }
}

fn scope_issues(scope: &super::EvidenceScope) -> impl Iterator<Item = EvidenceIssue> + '_ {
    let empty = [
        ("group ref", scope.group_ref.as_str()),
        ("service profile ref", scope.service_profile_ref.as_str()),
        ("acceleration id", scope.acceleration.acceleration_id.as_str()),
        ("base algorithm profile", scope.base.algorithm_profile.as_str()),
        ("base implementation profile", scope.base.implementation_profile.as_str()),
        ("base implementation ref", scope.base.implementation_ref.as_str()),
        ("environment ref", scope.environment_ref.as_str()),
    ]
    .into_iter()
    .filter(|(_, value)| value.trim().is_empty())
    .map(|(field, _)| EvidenceIssue::EmptyField(field));
    let is_zero_epoch = scope.generation == 0 || scope.config_epoch == 0 || scope.fencing_epoch == 0;
    empty.chain(is_zero_epoch.then_some(EvidenceIssue::ZeroEpoch))
}

fn payload_issues(
    payload: &super::EvidencePayload,
    resources: &crate::acceleration::blueprint::ResourceEnvelope,
) -> alloc::vec::Vec<EvidenceIssue> {
    match payload {
        super::EvidencePayload::Admission(admission) => admission_issues(admission).into_iter().flatten().collect(),
        super::EvidencePayload::FastCommitRange(range) => range_issues(*range).into_iter().flatten().collect(),
        super::EvidencePayload::Fallback(tally) => tally_issues(tally).into_iter().flatten().collect(),
        super::EvidencePayload::Recovery(recovery) => recovery_issues(recovery, resources),
        super::EvidencePayload::ViewTransition(transition) => {
            transition_issues(*transition).into_iter().flatten().collect()
        }
        super::EvidencePayload::AggregateHealth(window) => {
            window_issues(window, resources).into_iter().flatten().collect()
        }
        super::EvidencePayload::Benchmark(benchmark) => benchmark_issues(benchmark).into_iter().flatten().collect(),
        super::EvidencePayload::Rollback(rollback) => rollback_issues(rollback).into_iter().flatten().collect(),
    }
}

fn admission_issues(admission: &super::AdmissionEvidence) -> [Option<EvidenceIssue>; 4] {
    let has_issues = !admission.issues.is_empty();
    let is_consistent = match admission.outcome {
        super::AdmissionOutcome::BaseOnly | super::AdmissionOutcome::Admitted => !has_issues,
        super::AdmissionOutcome::FallbackToBase | super::AdmissionOutcome::Denied => has_issues,
    };
    [
        (!is_consistent).then_some(EvidenceIssue::AdmissionInconsistent),
        admission.voters.is_empty().then_some(EvidenceIssue::EmptyField("admission voters")),
        admission
            .replica_profile_ref
            .trim()
            .is_empty()
            .then_some(EvidenceIssue::EmptyField("replica profile ref")),
        admission.placement_ref.trim().is_empty().then_some(EvidenceIssue::EmptyField("placement ref")),
    ]
}

fn range_issues(range: super::CommitRange) -> [Option<EvidenceIssue>; 2] {
    let span = range.last_sequence.checked_sub(range.first_sequence).and_then(|width| width.checked_add(1));
    let is_count_in_range = span.is_some_and(|span| range.fast_committed > 0 && range.fast_committed <= span);
    [
        span.is_none().then_some(EvidenceIssue::CommitRangeInverted),
        (span.is_some() && !is_count_in_range).then_some(EvidenceIssue::CommitCountOutOfRange),
    ]
}

fn tally_issues(tally: &super::FallbackTally) -> [Option<EvidenceIssue>; 3] {
    [
        tally.window_ref.trim().is_empty().then_some(EvidenceIssue::EmptyField("fallback window ref")),
        tally.counts.is_empty().then_some(EvidenceIssue::EmptyTally),
        tally.counts.values().any(|count| *count == 0).then_some(EvidenceIssue::ZeroCount),
    ]
}

fn recovery_issues(
    recovery: &super::RecoveryEvidence,
    resources: &crate::acceleration::blueprint::ResourceEnvelope,
) -> alloc::vec::Vec<EvidenceIssue> {
    let distinct: alloc::collections::BTreeSet<&crate::quorate::OperationIdentity> = recovery.ordered.iter().collect();
    // A marker index past the platform's index range cannot precede the recovered commands.
    let is_marker_early = usize::try_from(recovery.marker_index).is_ok_and(|index| index <= recovery.ordered.len());
    let is_unbounded = !u32::try_from(recovery.ordered.len()).is_ok_and(|len| len <= resources.max_recovery_set);
    [
        (recovery.resumed_view <= recovery.last_normal_view).then_some(EvidenceIssue::ViewNotAhead),
        (distinct.len() != recovery.ordered.len()).then_some(EvidenceIssue::DuplicateRecoveredOperation),
        is_unbounded.then_some(EvidenceIssue::RecoverySetUnbounded),
        recovery.marker_ref.trim().is_empty().then_some(EvidenceIssue::EmptyField("recovery marker ref")),
        is_marker_early.then_some(EvidenceIssue::MarkerPrecedesRecoveredSet),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn transition_issues(transition: super::ViewTransition) -> [Option<EvidenceIssue>; 2] {
    let (from, to) = (transition.from, transition.to);
    let is_regressed = to.base_term < from.base_term || to.fencing_epoch < from.fencing_epoch;
    [
        (to.acceleration_view <= from.acceleration_view).then_some(EvidenceIssue::ViewNotAhead),
        is_regressed.then_some(EvidenceIssue::EpochRegressed),
    ]
}

fn window_issues(
    window: &super::AggregateWindow,
    resources: &crate::acceleration::blueprint::ResourceEnvelope,
) -> [Option<EvidenceIssue>; 5] {
    let is_overcounted = window.fast_commits.checked_add(window.fallbacks).is_none_or(|sum| sum > window.attempts)
        || window.conflicts > window.fallbacks;
    let is_latency_inverted = [window.fast_latency, window.base_latency]
        .iter()
        .any(|summary| summary.p50_micros > summary.p99_micros);
    let peaks = window.peaks;
    let is_over_envelope = peaks.inflight_fast_attempts > resources.max_inflight_fast_attempts
        || peaks.recovery_set > resources.max_recovery_set
        || peaks.fanout > resources.max_fanout_per_attempt;
    [
        window.window_ref.trim().is_empty().then_some(EvidenceIssue::EmptyField("aggregate window ref")),
        (window.first_tick > window.last_tick).then_some(EvidenceIssue::WindowInverted),
        is_overcounted.then_some(EvidenceIssue::AggregateInconsistent),
        is_latency_inverted.then_some(EvidenceIssue::LatencyInverted),
        is_over_envelope.then_some(EvidenceIssue::ResourceOverEnvelope),
    ]
}

fn benchmark_issues(benchmark: &super::BenchmarkDecision) -> [Option<EvidenceIssue>; 5] {
    let has_baseline = benchmark.arms.contains(&super::BenchmarkArm::Base)
        && benchmark.arms.contains(&super::BenchmarkArm::AccelerationDisabled);
    let has_acceleration_arm = benchmark.arms.contains(&super::BenchmarkArm::FixedAttempt)
        || benchmark.arms.contains(&super::BenchmarkArm::Adaptive);
    let is_unmeasured_benefit = benchmark.verdict == super::BenchmarkVerdict::Benefit && !has_acceleration_arm;
    [
        benchmark
            .benchmark_profile_ref
            .trim()
            .is_empty()
            .then_some(EvidenceIssue::EmptyField("benchmark profile ref")),
        benchmark
            .thresholds_ref
            .trim()
            .is_empty()
            .then_some(EvidenceIssue::EmptyField("benchmark thresholds ref")),
        benchmark.run_ref.trim().is_empty().then_some(EvidenceIssue::EmptyField("benchmark run ref")),
        (!has_baseline).then_some(EvidenceIssue::BaselineMissing),
        is_unmeasured_benefit.then_some(EvidenceIssue::AccelerationArmMissing),
    ]
}

fn rollback_issues(rollback: &super::RollbackEvidence) -> [Option<EvidenceIssue>; 3] {
    [
        rollback
            .rollback_posture_ref
            .trim()
            .is_empty()
            .then_some(EvidenceIssue::EmptyField("rollback posture ref")),
        rollback.reason_ref.trim().is_empty().then_some(EvidenceIssue::EmptyField("rollback reason ref")),
        (rollback.to != crate::acceleration::blueprint::EnablementPosture::Disabled)
            .then_some(EvidenceIssue::RollbackEnables),
    ]
}

//! Offline validation of evidence records, one issue family per payload.

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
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
    /// A benchmark record claims a benefit or non-regression instead of staying a non-claim.
    BenchmarkClaimed,
    CommitCountOutOfRange,
    CommitRangeInverted,
    DuplicateRecoveredOperation,
    /// A benchmark record measures one arm twice.
    DuplicateArm,
    EmptyField(&'static str),
    /// A benchmark record binds an environment or names an RTT-bound one; none is declared (H1).
    EnvironmentBound,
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
    /// A benchmark record names an accepted threshold set; no operator accepted one (H3).
    ThresholdAccepted,
    ViewNotAhead,
    WindowInverted,
    ZeroCount,
    ZeroEpoch,
}

impl core::fmt::Display for EvidenceIssue {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::EmptyField(field) => write!(formatter, "empty-field:{field}"),
            Self::AccelerationArmMissing => formatter.write_str("acceleration-arm-missing"),
            Self::AdmissionInconsistent => formatter.write_str("admission-inconsistent"),
            Self::AdmissionLink => formatter.write_str("admission-link"),
            Self::AggregateInconsistent => formatter.write_str("aggregate-inconsistent"),
            Self::BaselineMissing => formatter.write_str("baseline-missing"),
            Self::BenchmarkClaimed => formatter.write_str("benchmark-claimed"),
            Self::CommitCountOutOfRange => formatter.write_str("commit-count-out-of-range"),
            Self::CommitRangeInverted => formatter.write_str("commit-range-inverted"),
            Self::DuplicateRecoveredOperation => formatter.write_str("duplicate-recovered-operation"),
            Self::DuplicateArm => formatter.write_str("duplicate-arm"),
            Self::EmptyTally => formatter.write_str("empty-tally"),
            Self::EnvironmentBound => formatter.write_str("environment-bound"),
            Self::EpochRegressed => formatter.write_str("epoch-regressed"),
            Self::LatencyInverted => formatter.write_str("latency-inverted"),
            Self::MarkerPrecedesRecoveredSet => formatter.write_str("marker-precedes-recovered-set"),
            Self::NonClaimMissing => formatter.write_str("non-claim-missing"),
            Self::RecoverySetUnbounded => formatter.write_str("recovery-set-unbounded"),
            Self::ResourceOverEnvelope => formatter.write_str("resource-over-envelope"),
            Self::RollbackEnables => formatter.write_str("rollback-enables"),
            Self::ThresholdAccepted => formatter.write_str("threshold-accepted"),
            Self::ViewNotAhead => formatter.write_str("view-not-ahead"),
            Self::WindowInverted => formatter.write_str("window-inverted"),
            Self::ZeroCount => formatter.write_str("zero-count"),
            Self::ZeroEpoch => formatter.write_str("zero-epoch"),
        }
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
        super::EvidencePayload::Benchmark(benchmark) => super::measure::benchmark_issues(benchmark),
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

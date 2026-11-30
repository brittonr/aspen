//! Offline rejection of malformed evidence: each mutation of a valid record yields its issue.

type Issue = super::fixtures::Issue;
type Payload = super::fixtures::Payload;
type Record = super::fixtures::Record;
type RecoveryMutation = fn(&mut crate::acceleration::ledger::RecoveryEvidence);
type WindowMutation = fn(&mut crate::acceleration::ledger::AggregateWindow);
type RecordMutation = fn(&mut Record);

fn assert_rejects(payload: Payload, issue: Issue) {
    let issues = super::fixtures::issues_of(payload);
    assert!(issues.contains(&issue), "missing {issue} in {issues:?}");
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
#[test]
fn malformed_commit_ranges_and_fallback_tallies_reject() {
    let range = super::fixtures::range;
    let inverted = crate::acceleration::ledger::CommitRange {
        first_sequence: range().last_sequence + 1,
        ..range()
    };
    assert_rejects(Payload::FastCommitRange(inverted), Issue::CommitRangeInverted);
    for fast_committed in [0, range().last_sequence - range().first_sequence + 2] {
        let counted = crate::acceleration::ledger::CommitRange {
            fast_committed,
            ..range()
        };
        assert_rejects(Payload::FastCommitRange(counted), Issue::CommitCountOutOfRange);
    }
    let mut empty = super::fixtures::tally();
    empty.counts.clear();
    assert_rejects(Payload::Fallback(empty), Issue::EmptyTally);
    let mut zero = super::fixtures::tally();
    zero.counts.insert(crate::acceleration::ledger::FallbackClass::ResourceExhausted, 0);
    assert_rejects(Payload::Fallback(zero), Issue::ZeroCount);
    let mut unnamed = super::fixtures::tally();
    unnamed.window_ref.clear();
    assert_rejects(Payload::Fallback(unnamed), Issue::EmptyField("fallback window ref"));
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
#[test]
fn malformed_recoveries_and_view_transitions_reject() {
    let recovery = super::fixtures::recovery;
    let mutations: [(RecoveryMutation, Issue); 5] = [
        (|evidence| evidence.resumed_view = evidence.last_normal_view, Issue::ViewNotAhead),
        (|evidence| evidence.ordered.push(evidence.ordered[0].clone()), Issue::DuplicateRecoveredOperation),
        (|evidence| evidence.marker_ref.clear(), Issue::EmptyField("recovery marker ref")),
        (|evidence| evidence.marker_index = 3, Issue::MarkerPrecedesRecoveredSet),
        (
            |evidence| {
                evidence.ordered =
                    (0..=16).map(|index| crate::tests::support::operation(&format!("op-{index}"))).collect();
            },
            Issue::RecoverySetUnbounded,
        ),
    ];
    for (mutate, issue) in mutations {
        let mut evidence = recovery();
        mutate(&mut evidence);
        assert_rejects(Payload::Recovery(evidence), issue);
    }
    let mut stalled = super::fixtures::transition();
    stalled.to.acceleration_view = stalled.from.acceleration_view;
    assert_rejects(Payload::ViewTransition(stalled), Issue::ViewNotAhead);
    for regress in [
        |transition: &mut crate::acceleration::ledger::ViewTransition| transition.to.base_term = 0,
        |transition: &mut crate::acceleration::ledger::ViewTransition| transition.to.fencing_epoch = 0,
    ] {
        let mut regressed = super::fixtures::transition();
        regress(&mut regressed);
        assert_rejects(Payload::ViewTransition(regressed), Issue::EpochRegressed);
    }
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
#[test]
fn inconsistent_aggregate_windows_reject() {
    let mutations: [(WindowMutation, Issue); 8] = [
        (|window| window.window_ref.clear(), Issue::EmptyField("aggregate window ref")),
        (|window| window.first_tick = window.last_tick + 1, Issue::WindowInverted),
        (|window| window.fast_commits = window.attempts, Issue::AggregateInconsistent),
        (|window| window.conflicts = window.fallbacks + 1, Issue::AggregateInconsistent),
        (|window| window.fast_latency.p50_micros = window.fast_latency.p99_micros + 1, Issue::LatencyInverted),
        (|window| window.peaks.inflight_fast_attempts += 1, Issue::ResourceOverEnvelope),
        (|window| window.peaks.recovery_set = u32::MAX, Issue::ResourceOverEnvelope),
        (|window| window.peaks.fanout += 3, Issue::ResourceOverEnvelope),
    ];
    for (mutate, issue) in mutations {
        let mut window = super::fixtures::window();
        mutate(&mut window);
        assert_rejects(Payload::AggregateHealth(window), issue);
    }
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
// r[verify molten.consensus.fast_path_acceleration.nonclaims]
#[test]
fn unbaselined_benchmarks_and_enabling_rollbacks_reject() {
    let mut unbaselined = super::fixtures::benchmark();
    unbaselined
        .runs
        .retain(|run| run.arm != crate::acceleration::ledger::BenchmarkArm::AccelerationDisabled);
    assert_rejects(Payload::Benchmark(unbaselined), Issue::BaselineMissing);
    let mut unmeasured = super::fixtures::benchmark();
    unmeasured.runs.retain(|run| run.arm != crate::acceleration::ledger::BenchmarkArm::Adaptive);
    unmeasured.verdict = crate::acceleration::ledger::BenchmarkVerdict::Benefit;
    assert_rejects(Payload::Benchmark(unmeasured), Issue::AccelerationArmMissing);
    let mut unthresholded = super::fixtures::benchmark();
    unthresholded.thresholds_ref.clear();
    assert_rejects(Payload::Benchmark(unthresholded), Issue::EmptyField("benchmark thresholds ref"));
    let mut enabling = super::fixtures::rollback();
    enabling.to = crate::acceleration::blueprint::EnablementPosture::Enabled;
    assert_rejects(Payload::Rollback(enabling), Issue::RollbackEnables);
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
#[test]
fn inconsistent_admission_evidence_rejects() {
    let mut admitted_with_reasons = super::fixtures::admission();
    admitted_with_reasons.issues.push(crate::acceleration::compose::CompatibilityIssue::Disabled);
    assert_rejects(Payload::Admission(admitted_with_reasons), Issue::AdmissionInconsistent);
    let mut denied_without_reasons = super::fixtures::admission();
    denied_without_reasons.outcome = crate::acceleration::ledger::AdmissionOutcome::Denied;
    assert_rejects(Payload::Admission(denied_without_reasons), Issue::AdmissionInconsistent);
    let mut unplaced = super::fixtures::admission();
    unplaced.placement_ref.clear();
    assert_rejects(Payload::Admission(unplaced), Issue::EmptyField("placement ref"));
}

// r[verify molten.consensus.fast_path_acceleration.evidence]
// r[verify molten.consensus.fast_path_acceleration.nonclaims]
#[test]
fn unlinked_unscoped_or_overclaiming_records_reject() {
    let mutations: [(RecordMutation, Issue); 6] = [
        (|record| record.admission_ref = None, Issue::AdmissionLink),
        (|record| record.admission_ref = Some(" ".to_owned()), Issue::AdmissionLink),
        (|record| _ = record.non_claims.remove("no-performance-proof"), Issue::NonClaimMissing),
        (|record| record.scope.fencing_epoch = 0, Issue::ZeroEpoch),
        (|record| record.scope.config_epoch = 0, Issue::ZeroEpoch),
        (|record| record.scope.group_ref.clear(), Issue::EmptyField("group ref")),
    ];
    for (mutate, issue) in mutations {
        let mut record = super::fixtures::record(Payload::FastCommitRange(super::fixtures::range()));
        mutate(&mut record);
        let issues = record.validate(&super::fixtures::resources());
        assert!(issues.contains(&issue), "missing {issue} in {issues:?}");
    }
    let mut linked_admission = super::fixtures::record(Payload::Admission(super::fixtures::admission()));
    linked_admission.admission_ref = Some("blake3:another-admission".to_owned());
    assert_eq!(linked_admission.validate(&super::fixtures::resources()), vec![Issue::AdmissionLink]);
}

// r[verify molten.consensus.no_std_raft_and_reliability_kernels]
#[test]
fn evidence_issues_name_their_family() {
    assert_eq!(
        crate::Rejection::from(Issue::MarkerPrecedesRecoveredSet).to_string(),
        "acceleration-evidence:marker-precedes-recovered-set"
    );
    assert_eq!(Issue::EmptyField("group ref").to_string(), "empty-field:group ref");
}

//! One valid evidence record per payload kind, bound to the admitted three-replica service.

pub(super) type Record = crate::acceleration::ledger::EvidenceRecord;
pub(super) type Payload = crate::acceleration::ledger::EvidencePayload;
pub(super) type Issue = crate::acceleration::ledger::EvidenceIssue;

const THREE: usize = crate::tests::support::THREE_NODES;
const VIEW: u64 = 3;
const TERM: u64 = 5;
const FENCING_EPOCH: u64 = 2;
const FIRST_SEQUENCE: u64 = 10;
const LAST_SEQUENCE: u64 = 19;
const FAST_COMMITTED: u64 = 8;
const CONFLICTS: u64 = 2;
const RECOVERED: usize = 3;
const MARKER_INDEX: u64 = 42;
const LAST_TICK: u64 = 600;
const ATTEMPTS: u64 = 100;
const FAST_COMMITS: u64 = 90;
const FALLBACKS: u64 = 10;
const P50_MICROS: u64 = 400;
const P99_MICROS: u64 = 900;

pub(super) fn resources() -> crate::acceleration::blueprint::ResourceEnvelope {
    super::super::fixtures::descriptor(THREE).resources
}

pub(super) fn scope() -> crate::acceleration::ledger::EvidenceScope {
    crate::acceleration::ledger::EvidenceScope {
        group_ref: "molten-kv-3-replica-group".to_owned(),
        service_profile_ref: "molten-kv-fastpath-3-replica-service-v1".to_owned(),
        acceleration: super::super::fixtures::identity(),
        generation: super::super::fixtures::GENERATION,
        base: super::super::fixtures::base_identity(),
        environment_ref: super::super::fixtures::ENVIRONMENT.to_owned(),
        config_epoch: 1,
        fencing_epoch: FENCING_EPOCH,
    }
}

/// A record of `payload` linked to the admission evidence, with every required non-claim.
pub(super) fn record(payload: Payload) -> Record {
    let admission_ref = (!matches!(payload, Payload::Admission(_))).then(|| "blake3:admission-evidence".to_owned());
    Record {
        scope: scope(),
        admission_ref,
        payload,
        non_claims: crate::tests::support::strings(crate::acceleration::blueprint::required_non_claims()),
    }
}

pub(super) fn admission() -> crate::acceleration::ledger::AdmissionEvidence {
    let decision = super::super::fixtures::admit(
        &super::super::fixtures::descriptor(THREE),
        &super::super::fixtures::group(THREE),
    );
    crate::acceleration::ledger::AdmissionEvidence::observe(
        &decision,
        crate::envelope::SelectionMode::DeterministicSimulation,
        &super::super::berth::fixtures::replica(THREE),
    )
}

pub(super) fn range() -> crate::acceleration::ledger::CommitRange {
    crate::acceleration::ledger::CommitRange {
        acceleration_view: VIEW,
        base_term: TERM,
        first_sequence: FIRST_SEQUENCE,
        last_sequence: LAST_SEQUENCE,
        fast_committed: FAST_COMMITTED,
    }
}

pub(super) fn tally() -> crate::acceleration::ledger::FallbackTally {
    crate::acceleration::ledger::FallbackTally {
        window_ref: "window-0".to_owned(),
        acceleration_view: VIEW,
        base_term: TERM,
        counts: [
            (
                crate::acceleration::ledger::FallbackClass::Attempt(crate::quorate::FallbackReason::Conflict),
                CONFLICTS,
            ),
            (crate::acceleration::ledger::FallbackClass::RoutedOriginalOnly, 1),
        ]
        .into_iter()
        .collect(),
    }
}

pub(super) fn recovery() -> crate::acceleration::ledger::RecoveryEvidence {
    crate::acceleration::ledger::RecoveryEvidence {
        last_normal_view: VIEW,
        resumed_view: VIEW + 1,
        base_term: TERM + 1,
        ordered: (0..RECOVERED).map(|index| crate::tests::support::operation(&format!("put-{index}"))).collect(),
        marker_ref: "blake3:recovery-marker".to_owned(),
        marker_index: MARKER_INDEX,
    }
}

pub(super) fn transition() -> crate::acceleration::ledger::ViewTransition {
    let from = crate::acceleration::ledger::ViewEpoch {
        acceleration_view: VIEW,
        base_term: TERM,
        fencing_epoch: FENCING_EPOCH,
    };
    let to = crate::acceleration::ledger::ViewEpoch {
        acceleration_view: VIEW + 1,
        base_term: TERM + 1,
        ..from
    };
    crate::acceleration::ledger::ViewTransition {
        from,
        to,
        cause: crate::acceleration::ledger::ViewCause::BaseViewChange,
    }
}

pub(super) fn window() -> crate::acceleration::ledger::AggregateWindow {
    let latency = crate::acceleration::ledger::LatencySummary {
        samples: ATTEMPTS,
        p50_micros: P50_MICROS,
        p99_micros: P99_MICROS,
    };
    crate::acceleration::ledger::AggregateWindow {
        window_ref: "window-0".to_owned(),
        first_tick: 0,
        last_tick: LAST_TICK,
        attempts: ATTEMPTS,
        fast_commits: FAST_COMMITS,
        fallbacks: FALLBACKS,
        conflicts: CONFLICTS,
        fast_latency: latency,
        base_latency: latency,
        availability: crate::acceleration::compose::PathAvailability {
            base_available: true,
            fast_available: true,
        },
        peaks: crate::acceleration::ledger::ResourcePeaks {
            inflight_fast_attempts: resources().max_inflight_fast_attempts,
            recovery_set: 1,
            fanout: u32::try_from(THREE).expect("bounded fanout"),
        },
    }
}

pub(super) fn benchmark() -> crate::acceleration::ledger::BenchmarkDecision {
    crate::acceleration::ledger::BenchmarkDecision {
        benchmark_profile_ref: "loopback-benchmark-v1".to_owned(),
        thresholds_ref: "loopback-thresholds-v1".to_owned(),
        run_ref: "blake3:benchmark-run".to_owned(),
        arms: [
            crate::acceleration::ledger::BenchmarkArm::Base,
            crate::acceleration::ledger::BenchmarkArm::AccelerationDisabled,
            crate::acceleration::ledger::BenchmarkArm::Adaptive,
        ]
        .into_iter()
        .collect(),
        verdict: crate::acceleration::ledger::BenchmarkVerdict::NonRegression,
    }
}

pub(super) fn rollback() -> crate::acceleration::ledger::RollbackEvidence {
    crate::acceleration::ledger::RollbackEvidence {
        rollback_posture_ref: "disable-acceleration-v1".to_owned(),
        reason_ref: "blake3:operator-rollback".to_owned(),
        from: crate::acceleration::blueprint::EnablementPosture::Enabled,
        to: crate::acceleration::blueprint::EnablementPosture::Disabled,
    }
}

/// One valid record per payload kind.
pub(super) fn every_kind() -> [Record; 8] {
    [
        record(Payload::Admission(admission())),
        record(Payload::FastCommitRange(range())),
        record(Payload::Fallback(tally())),
        record(Payload::Recovery(recovery())),
        record(Payload::ViewTransition(transition())),
        record(Payload::AggregateHealth(window())),
        record(Payload::Benchmark(benchmark())),
        record(Payload::Rollback(rollback())),
    ]
}

/// The issues of `payload` in an otherwise valid record.
pub(super) fn issues_of(payload: Payload) -> Vec<Issue> {
    record(payload).validate(&resources())
}

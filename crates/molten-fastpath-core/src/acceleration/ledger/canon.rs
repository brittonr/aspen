//! Canonical material of evidence records: a value tree in the Preserves subset the shell hashes
//! through `crate::preserves_rail` (records with symbol labels, symbols, strings, unsigned
//! integers, booleans, sequences). Field order is fixed and sets are emitted sorted.

/// One canonical evidence value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Material {
    Record {
        label: &'static str,
        fields: alloc::vec::Vec<Material>,
    },
    Symbol(&'static str),
    Text(alloc::string::String),
    Count(u64),
    Flag(bool),
    Sequence(alloc::vec::Vec<Material>),
}

impl Material {
    fn text(value: &str) -> Self {
        Self::Text(alloc::string::String::from(value))
    }

    fn optional(value: Option<Self>) -> Self {
        match value {
            None => Self::Symbol("none"),
            Some(value) => Self::Record {
                label: "some",
                fields: alloc::vec![value],
            },
        }
    }

    fn texts<'a>(values: impl Iterator<Item = &'a alloc::string::String>) -> Self {
        Self::Sequence(values.map(|value| Self::text(value)).collect())
    }
}

fn record<const N: usize>(label: &'static str, fields: [Material; N]) -> Material {
    Material::Record {
        label,
        fields: alloc::vec::Vec::from(fields),
    }
}

impl super::EvidenceRecord {
    /// The canonical material of the whole record: schema, scope, admission link, payload, and
    /// non-claims. Equal records yield equal material; any field change changes it.
    // r[impl molten.consensus.fast_path_acceleration.evidence]
    pub fn canonical_material(&self) -> Material {
        let scope = &self.scope;
        let scope_material = record("scope", [
            Material::text(&scope.group_ref),
            Material::text(&scope.service_profile_ref),
            Material::text(&scope.acceleration.acceleration_id),
            Material::Count(u64::from(scope.acceleration.version)),
            Material::Count(scope.generation),
            Material::text(&scope.base.algorithm_profile),
            Material::text(&scope.base.implementation_profile),
            Material::text(&scope.base.implementation_ref),
            Material::text(&scope.environment_ref),
            Material::Count(scope.config_epoch),
            Material::Count(scope.fencing_epoch),
        ]);
        record("fastpath-acceleration-evidence", [
            Material::text(super::EVIDENCE_SCHEMA),
            scope_material,
            Material::optional(self.admission_ref.as_deref().map(Material::text)),
            self.payload.canonical_material(),
            Material::texts(self.non_claims.iter()),
        ])
    }
}

impl super::EvidencePayload {
    pub fn canonical_material(&self) -> Material {
        match self {
            Self::Admission(admission) => admission_material(admission),
            Self::FastCommitRange(range) => record("fast-commit-range", [
                Material::Count(range.acceleration_view),
                Material::Count(range.base_term),
                Material::Count(range.first_sequence),
                Material::Count(range.last_sequence),
                Material::Count(range.fast_committed),
            ]),
            Self::Fallback(tally) => fallback_material(tally),
            Self::Recovery(recovery) => recovery_material(recovery),
            Self::ViewTransition(transition) => record("view-transition", [
                view_epoch(transition.from),
                view_epoch(transition.to),
                Material::Symbol(view_cause(transition.cause)),
            ]),
            Self::AggregateHealth(window) => aggregate_material(window),
            Self::Benchmark(benchmark) => benchmark_material(benchmark),
            Self::Rollback(rollback) => record("rollback", [
                Material::text(&rollback.rollback_posture_ref),
                Material::text(&rollback.reason_ref),
                Material::Symbol(enablement(rollback.from)),
                Material::Symbol(enablement(rollback.to)),
            ]),
        }
    }
}

fn admission_material(admission: &super::AdmissionEvidence) -> Material {
    let issues = admission.issues.iter().map(|issue| Material::Text(alloc::format!("{issue}"))).collect();
    record("admission", [
        Material::Symbol(selection(admission.selection)),
        Material::Symbol(outcome(admission.outcome)),
        Material::Sequence(issues),
        Material::texts(admission.voters.iter()),
        Material::text(&admission.replica_profile_ref),
        Material::text(&admission.placement_ref),
    ])
}

fn fallback_material(tally: &super::FallbackTally) -> Material {
    let counts = tally
        .counts
        .iter()
        .map(|(class, count)| {
            record("fallback-count", [Material::Symbol(fallback_class(*class)), Material::Count(*count)])
        })
        .collect();
    record("fallback", [
        Material::text(&tally.window_ref),
        Material::Count(tally.acceleration_view),
        Material::Count(tally.base_term),
        Material::Sequence(counts),
    ])
}

fn recovery_material(recovery: &super::RecoveryEvidence) -> Material {
    let ordered = recovery.ordered.iter().map(operation).collect();
    record("recovery", [
        Material::Count(recovery.last_normal_view),
        Material::Count(recovery.resumed_view),
        Material::Count(recovery.base_term),
        Material::Sequence(ordered),
        Material::text(&recovery.marker_ref),
        Material::Count(recovery.marker_index),
    ])
}

fn aggregate_material(window: &super::AggregateWindow) -> Material {
    let peaks = window.peaks;
    record("aggregate-health", [
        Material::text(&window.window_ref),
        Material::Count(window.first_tick),
        Material::Count(window.last_tick),
        Material::Count(window.attempts),
        Material::Count(window.fast_commits),
        Material::Count(window.fallbacks),
        Material::Count(window.conflicts),
        latency(window.fast_latency),
        latency(window.base_latency),
        Material::Flag(window.availability.base_available),
        Material::Flag(window.availability.fast_available),
        record("resource-peaks", [
            Material::Count(u64::from(peaks.inflight_fast_attempts)),
            Material::Count(u64::from(peaks.recovery_set)),
            Material::Count(u64::from(peaks.fanout)),
        ]),
    ])
}

fn benchmark_material(benchmark: &super::BenchmarkDecision) -> Material {
    let arms = benchmark.arms.iter().map(|arm| Material::Symbol(benchmark_arm(*arm))).collect();
    record("benchmark", [
        Material::text(&benchmark.benchmark_profile_ref),
        Material::text(&benchmark.thresholds_ref),
        Material::text(&benchmark.run_ref),
        Material::Sequence(arms),
        Material::Symbol(verdict(benchmark.verdict)),
    ])
}

fn operation(identity: &crate::quorate::OperationIdentity) -> Material {
    record("operation", [
        Material::text(&identity.command_ref),
        Material::text(&identity.session_ref),
        Material::Count(identity.session_sequence),
        Material::text(&identity.group_ref),
        Material::Count(identity.extension_generation),
        Material::text(&identity.application_schema_ref),
        Material::text(&identity.policy_ref),
        Material::text(&identity.authority_ref),
        Material::text(&identity.resource_ref),
        Material::Count(identity.engine_epoch),
    ])
}

fn view_epoch(epoch: super::ViewEpoch) -> Material {
    record("view-epoch", [
        Material::Count(epoch.acceleration_view),
        Material::Count(epoch.base_term),
        Material::Count(epoch.fencing_epoch),
    ])
}

fn latency(summary: super::LatencySummary) -> Material {
    record("latency", [
        Material::Count(summary.samples),
        Material::Count(summary.p50_micros),
        Material::Count(summary.p99_micros),
    ])
}

fn selection(mode: crate::envelope::SelectionMode) -> &'static str {
    match mode {
        crate::envelope::SelectionMode::PureModel => "pure-model",
        crate::envelope::SelectionMode::DeterministicSimulation => "deterministic-simulation",
        crate::envelope::SelectionMode::Live => "live",
        #[cfg(feature = "test-fixtures")]
        crate::envelope::SelectionMode::ExperimentalLoopbackHarness => "experimental-loopback-harness",
        crate::envelope::SelectionMode::Production => "production",
    }
}

fn outcome(outcome: super::AdmissionOutcome) -> &'static str {
    match outcome {
        super::AdmissionOutcome::BaseOnly => "base-only",
        super::AdmissionOutcome::Admitted => "admitted",
        super::AdmissionOutcome::FallbackToBase => "fallback-to-base",
        super::AdmissionOutcome::Denied => "denied",
    }
}

fn fallback_class(class: super::FallbackClass) -> &'static str {
    match class {
        super::FallbackClass::Attempt(reason) => fallback_reason(reason),
        super::FallbackClass::RoutedOriginalOnly => "routed-original-only",
        super::FallbackClass::ResourceExhausted => "resource-exhausted",
        super::FallbackClass::FastPathUnavailable => "fast-path-unavailable",
    }
}

fn fallback_reason(reason: crate::quorate::FallbackReason) -> &'static str {
    match reason {
        crate::quorate::FallbackReason::Conflict => "conflict",
        crate::quorate::FallbackReason::IdentityMismatch => "identity-mismatch",
        crate::quorate::FallbackReason::InsufficientAcknowledgements => "insufficient-acknowledgements",
        crate::quorate::FallbackReason::MissingProposerAcknowledgement => "missing-proposer-acknowledgement",
        crate::quorate::FallbackReason::MissingProposerPromise => "missing-proposer-promise",
        crate::quorate::FallbackReason::MixedView => "mixed-view",
        crate::quorate::FallbackReason::OriginalPathUnavailable => "original-path-unavailable",
        crate::quorate::FallbackReason::ReorderingProposer => "reordering-proposer",
    }
}

fn view_cause(cause: super::ViewCause) -> &'static str {
    match cause {
        super::ViewCause::BaseViewChange => "base-view-change",
        super::ViewCause::RecoveryResumed => "recovery-resumed",
        super::ViewCause::FencingAdvanced => "fencing-advanced",
    }
}

fn benchmark_arm(arm: super::BenchmarkArm) -> &'static str {
    match arm {
        super::BenchmarkArm::Base => "base",
        super::BenchmarkArm::AccelerationDisabled => "acceleration-disabled",
        super::BenchmarkArm::FixedAttempt => "fixed-attempt",
        super::BenchmarkArm::Adaptive => "adaptive",
    }
}

fn verdict(verdict: super::BenchmarkVerdict) -> &'static str {
    match verdict {
        super::BenchmarkVerdict::NonRegression => "non-regression",
        super::BenchmarkVerdict::Benefit => "benefit",
        super::BenchmarkVerdict::Regression => "regression",
        super::BenchmarkVerdict::Inconclusive => "inconclusive",
    }
}

fn enablement(posture: crate::acceleration::blueprint::EnablementPosture) -> &'static str {
    match posture {
        crate::acceleration::blueprint::EnablementPosture::Disabled => "disabled",
        crate::acceleration::blueprint::EnablementPosture::Enabled => "enabled",
    }
}

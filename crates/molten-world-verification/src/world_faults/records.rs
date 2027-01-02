mod subscriber;

use molten_core::world_faults::*;

pub const WORLD_FAULT_RECEIPT_RECORD: &str = "molten-world-fault-conformance-receipt-v2";

const WORLD_FAULT_RECEIPT_CONTEXT: &str = "onixresearch.molten.world-fault-conformance.record.v2";
const MAX_WORLD_FAULT_RECEIPT_BYTES: usize = 1_048_576;

pub type CanonicalFaultReceipt = molten_preserves_shell::CanonicalRecord;

// r[impl molten.world_faults.receipt]
pub fn canonical_fault_receipt(
    receipt: &ChaosConformanceReceipt,
    profile: &ChaosSpec,
) -> molten_node_host::error::Result<CanonicalFaultReceipt> {
    let issues = validate_chaos_voucher(receipt, profile);
    if !issues.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "world fault receipt denied: {issues:?}"
        )));
    }
    let value = record(WORLD_FAULT_RECEIPT_RECORD, vec![
        string(receipt.schema),
        field("source-revision", string(&receipt.source_revision)),
        field("inventory-ref", string(&receipt.inventory_ref)),
        field("profile-ref", string(&receipt.profile_ref)),
        field("adapter-refs", sequence(receipt.adapter_refs.iter().map(string).collect())),
        field("schedule-refs", sequence(receipt.schedule_refs.iter().map(string).collect())),
        limits_value(receipt.limits),
        field("results", sequence(receipt.results.iter().map(result_value).collect())),
        field("schedules", sequence(receipt.schedules.iter().map(schedule_result_value).collect())),
        field("subscriber", subscriber::result_value(&receipt.subscriber)),
        field("unsupported-rows", sequence(receipt.unsupported_rows.iter().map(unsupported_value).collect())),
        field("decision", string(receipt.decision.as_str())),
        field("mutation-authorized-by-evidence", boolean(receipt.mutation_authorized_by_evidence)),
        field("cleanup-authorized-by-evidence", boolean(receipt.cleanup_authorized_by_evidence)),
        field(
            "non-claims",
            sequence(receipt.non_claims.iter().map(|non_claim| string(non_claim.as_str())).collect()),
        ),
    ]);
    let limit_bytes = u64::try_from(MAX_WORLD_FAULT_RECEIPT_BYTES)
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("world fault receipt byte limit overflow"))?;
    debug_assert!(issues.is_empty());
    debug_assert!(!receipt.schema.is_empty());
    molten_preserves_shell::bounded_keyed_canonical_record(
        molten_preserves_shell::KeyedRecordScope {
            context: WORLD_FAULT_RECEIPT_CONTEXT,
            kind: WORLD_FAULT_RECEIPT_RECORD,
        },
        value,
        Some(limit_bytes),
    )
}

fn limits_value(limits: ChaosLimits) -> preserves::IOValue {
    record("limits", vec![
        field("max-cases", usize_value(limits.max_cases)),
        field("max-schedules", usize_value(limits.max_schedules)),
        field("max-schedule-steps", usize_value(limits.max_schedule_steps)),
        field("max-adapters", usize_value(limits.max_adapters)),
        field("max-observations", usize_value(limits.max_observations)),
        field("max-unsupported-rows", usize_value(limits.max_unsupported_rows)),
        field("max-restarts", number(u64::from(limits.max_restarts))),
    ])
}

fn result_value(result: &ChaosConformanceResult) -> preserves::IOValue {
    record("case-result", vec![
        field("case-id", string(&result.case_id)),
        field("mutation", string(result.mutation.as_str())),
        field("phase", string(result.phase.as_str())),
        field("expected-decision", string(result.expected_decision.as_str())),
        field("observed-decision", string(result.observed_decision.as_str())),
        observation_value(&result.observation),
        field("disposition", string(result.disposition.as_str())),
        field("diagnostics", sequence(result.diagnostics.iter().map(|issue| string(issue_code(issue))).collect())),
    ])
}

fn observation_value(observation: &ChaosOperationSighting) -> preserves::IOValue {
    record("observation", vec![
        field("operation-id", string(&observation.operation_id)),
        field("submission", string(submission_name(observation.submission))),
        field("response", string(response_name(observation.response))),
        field("read-back", read_back_value(&observation.read_back)),
        field("owner-decision", string(observation.owner_decision.as_str())),
        field("whole-store-rollback", boolean(observation.whole_store_rollback)),
        field("cleanup-authorized", boolean(observation.cleanup_authorized)),
    ])
}

fn read_back_value(read_back: &DurableReadBack) -> preserves::IOValue {
    record("durable-read-back", vec![
        field("status", string(read_back_name(read_back.status))),
        field("state-ref", optional_string(read_back.state_ref.as_deref())),
        field("record-ref", optional_string(read_back.record_ref.as_deref())),
        field("observed-generation", optional_number(read_back.observed_generation)),
        field("independent-witness", boolean(read_back.independent_witness)),
    ])
}

fn schedule_result_value(result: &ConcurrentScheduleResult) -> preserves::IOValue {
    record("schedule-result", vec![
        field("schedule-id", string(&result.schedule_id)),
        field("observations", sequence(result.observations.iter().map(concurrent_observation_value).collect())),
        field("scheduler-choices", sequence(result.scheduler_choices.iter().map(scheduler_choice_value).collect())),
        field("disposition", string(result.disposition.as_str())),
        field("diagnostics", sequence(result.diagnostics.iter().map(|issue| string(issue_code(issue))).collect())),
    ])
}

fn concurrent_observation_value(observation: &ConcurrentOperationSighting) -> preserves::IOValue {
    record("concurrent-observation", vec![
        field("operation-id", string(&observation.operation_id)),
        field("mutation", string(observation.mutation.as_str())),
        field("expected-generation", number(observation.expected_generation)),
        field("pre-state-ref", string(&observation.pre_state_ref)),
        field("outcome", string(concurrent_outcome_name(observation.outcome))),
        field("effect-release-count", number(u64::from(observation.effect_release_count))),
    ])
}

fn scheduler_choice_value(choice: &molten_core::fabric_simulation::EligibleChoice) -> preserves::IOValue {
    record("scheduler-choice", vec![
        field("kind", string(choice.kind.as_str())),
        field("choice-id", string(&choice.choice_id)),
        field("node-id", string(&choice.node_id)),
        field("generation", number(choice.generation)),
        field("ready-at-tick", number(choice.ready_at_tick)),
    ])
}

fn unsupported_value(row: &UnsupportedConformanceRow) -> preserves::IOValue {
    record("unsupported-row", vec![
        field("mutation", string(row.mutation.as_str())),
        field("case-id", string(&row.case_id)),
        field("reason", string(row.reason.as_str())),
    ])
}

fn submission_name(observation: SubmissionSighting) -> &'static str {
    match observation {
        SubmissionSighting::NotSubmitted => "not-submitted",
        SubmissionSighting::PossiblySubmitted => "possibly-submitted",
        SubmissionSighting::DurablySubmitted => "durably-submitted",
    }
}

fn response_name(observation: ResponseSighting) -> &'static str {
    match observation {
        ResponseSighting::NotExpected => "not-expected",
        ResponseSighting::Received => "received",
        ResponseSighting::Lost => "lost",
    }
}

fn read_back_name(status: DurableReadBackStatus) -> &'static str {
    match status {
        DurableReadBackStatus::Prior => "prior",
        DurableReadBackStatus::Applied => "applied",
        DurableReadBackStatus::Missing => "missing",
        DurableReadBackStatus::Corrupt => "corrupt",
        DurableReadBackStatus::Contradictory => "contradictory",
    }
}

fn concurrent_outcome_name(outcome: ConcurrentOutcome) -> &'static str {
    match outcome {
        ConcurrentOutcome::Applied => "applied",
        ConcurrentOutcome::AlreadyComplete => "already-complete",
        ConcurrentOutcome::Stale => "stale",
        ConcurrentOutcome::Superseded => "superseded",
        ConcurrentOutcome::Conflict => "conflict",
        ConcurrentOutcome::Uncertain => "uncertain",
        ConcurrentOutcome::Denied => "denied",
    }
}

fn issue_code(issue: &ChaosError) -> &'static str {
    match issue {
        ChaosError::SchemaMismatch(_) => "schema-mismatch",
        ChaosError::InventoryVersionMismatch => "inventory-version-mismatch",
        ChaosError::InventoryRowCount { .. } => "inventory-row-count",
        ChaosError::MissingMutation(_) => "missing-mutation",
        ChaosError::DuplicateMutation(_) => "duplicate-mutation",
        ChaosError::UnknownProductMutation(_) => "unknown-product-mutation",
        ChaosError::ProductMutationMissing(_) => "product-mutation-missing",
        ChaosError::InventoryContractMismatch(_) => "inventory-contract-mismatch",
        ChaosError::MissingRequiredPhase { .. } => "missing-required-phase",
        ChaosError::MissingRequiredFailureCase { .. } => "missing-required-failure-case",
        ChaosError::WitnessSupportOverclaim => "witness-support-overclaim",
        ChaosError::InvalidLimit(_) => "invalid-limit",
        ChaosError::BoundExceeded { .. } => "bound-exceeded",
        ChaosError::EmptyIdentifier(_) => "empty-identifier",
        ChaosError::MalformedReference { .. } => "malformed-reference",
        ChaosError::IdentityLengthOverflow(_) => "identity-length-overflow",
        ChaosError::DuplicateAdapter(_) => "duplicate-adapter",
        ChaosError::AdapterOwnerMissing(_) => "adapter-owner-missing",
        ChaosError::DuplicateCase(_) => "duplicate-case",
        ChaosError::CaseMutationMissing(_) => "case-mutation-missing",
        ChaosError::CaseAdapterMissing(_) => "case-adapter-missing",
        ChaosError::CasePhaseNotRequired { .. } => "case-phase-not-required",
        ChaosError::CaseExpectedDecisionMismatch { .. } => "case-expected-decision-mismatch",
        ChaosError::DuplicateSchedule(_) => "duplicate-schedule",
        ChaosError::ScheduleMutationMismatch(_) => "schedule-mutation-mismatch",
        ChaosError::SchedulePositionGap { .. } => "schedule-position-gap",
        ChaosError::ScheduleOperationMissing(_) => "schedule-operation-missing",
        ChaosError::ScheduleStepBoundExceeded { .. } => "schedule-step-bound-exceeded",
        ChaosError::ScheduleNodeGenerationZero(_) => "schedule-node-generation-zero",
        ChaosError::ObservationMissing(_) => "observation-missing",
        ChaosError::DuplicateObservation(_) => "duplicate-observation",
        ChaosError::ObservationOperationMismatch(_) => "observation-operation-mismatch",
        ChaosError::ObservationPhaseMismatch(_) => "observation-phase-mismatch",
        ChaosError::OwnerDecisionMismatch { .. } => "owner-decision-mismatch",
        ChaosError::SuccessWithoutDurableReadBack(_) => "success-without-durable-read-back",
        ChaosError::UnsafeRetryAfterPossibleSubmit(_) => "unsafe-retry-after-possible-submit",
        ChaosError::MissingStateBecameSuccess(_) => "missing-state-became-success",
        ChaosError::CorruptStateMisclassified(_) => "corrupt-state-misclassified",
        ChaosError::ContradictoryStateMisclassified(_) => "contradictory-state-misclassified",
        ChaosError::LocalRollbackDetectionOverclaim(_) => "local-rollback-detection-overclaim",
        ChaosError::UnsafeCleanupAuthority(_) => "unsafe-cleanup-authority",
        ChaosError::ConcurrentObservationMissing(_) => "concurrent-observation-missing",
        ChaosError::ConcurrentObservationUnexpected(_) => "concurrent-observation-unexpected",
        ChaosError::ConcurrentBindingMismatch(_) => "concurrent-binding-mismatch",
        ChaosError::MultipleLinearizations { .. } => "multiple-linearizations",
        ChaosError::DuplicateEffectRelease { .. } => "duplicate-effect-release",
        ChaosError::UnsupportedRowDropped(_) => "unsupported-row-dropped",
        ChaosError::ReceiptNonClaimMissing(_) => "receipt-non-claim-missing",
        ChaosError::EvidenceAuthorityOverclaim => "evidence-authority-overclaim",
        ChaosError::SubscriberInvalidCase(_) => "subscriber-invalid-case",
        ChaosError::SubscriberObservationMismatch(_) => "subscriber-observation-mismatch",
    }
}

fn optional_string(value: Option<&str>) -> preserves::IOValue {
    value.map_or_else(|| record("none", Vec::new()), |value| record("some", vec![string(value)]))
}

fn optional_number(value: Option<u64>) -> preserves::IOValue {
    molten_preserves_shell::optional_u64_value(value)
}

fn usize_value(value: usize) -> preserves::IOValue {
    u64::try_from(value).map_or_else(|_| number(u64::MAX), number)
}

fn boolean(value: bool) -> preserves::IOValue {
    record(if value { "true" } else { "false" }, Vec::new())
}

fn number(value: u64) -> preserves::IOValue {
    molten_preserves_shell::u64_value(value)
}

fn field(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    record(label, vec![value])
}

fn string(value: impl AsRef<str>) -> preserves::IOValue {
    molten_preserves_shell::string(value.as_ref())
}

fn sequence(values: Vec<preserves::IOValue>) -> preserves::IOValue {
    molten_preserves_shell::sequence(values)
}

fn record(label: &'static str, fields: Vec<preserves::IOValue>) -> preserves::IOValue {
    molten_preserves_shell::record(label, fields)
}

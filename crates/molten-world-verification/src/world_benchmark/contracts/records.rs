use molten_core::world_benchmark::*;

const WORLD_BENCHMARK_RECORD_CONTEXT: &str = "onixresearch.molten.world-benchmark.record.v1";
const PLAN_RECORD: &str = "molten-world-benchmark-plan-v1";
const RECEIPT_RECORD: &str = "molten-world-benchmark-receipt-v1";

pub type CanonicalSuiteRecord = molten_preserves_shell::CanonicalRecord;

pub fn canonical_suite_plan(plan: &PerfPlan) -> molten_node_host::error::Result<CanonicalSuiteRecord> {
    require_non_claims(&plan.non_claims)?;
    let encoded = canonical(
        "plan",
        record(PLAN_RECORD, vec![
            field("plan-ref", string(&plan.plan_ref)),
            field("profile-ref", string(&plan.profile_ref)),
            field("source-revision", string(&plan.source_revision)),
            field("dataset-ref", string(&plan.dataset_ref)),
            field("class", string(plan.class.as_str())),
            field("preparation", string(plan.preparation.as_str())),
            field("operations", sequence(plan.operations.iter().map(|operation| string(operation.as_str())).collect())),
            field("repetitions", number(u64::from(plan.repetitions))),
            field("adapters", sequence(plan.adapters.iter().map(string).collect())),
            field("hardware-cohort", string(&plan.hardware_cohort)),
            bounds_value(&plan.bounds),
            field("thresholds", sequence(plan.thresholds.iter().map(threshold_value).collect())),
            non_claims(),
        ]),
    )?;
    debug_assert!(!encoded.bytes.is_empty());
    debug_assert!(!encoded.record_ref.is_empty());
    Ok(encoded)
}

pub fn canonical_suite_receipt(receipt: &PerfReceipt) -> molten_node_host::error::Result<CanonicalSuiteRecord> {
    require_non_claims(&receipt.non_claims)?;
    if !validate_perf_voucher(receipt, &receipt.source_revision).is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness("world benchmark receipt is invalid"));
    }
    let encoded = canonical(
        "receipt",
        record(RECEIPT_RECORD, vec![
            field("receipt-ref", string(&receipt.receipt_ref)),
            field("plan-ref", string(&receipt.plan_ref)),
            field("consumer-id", string(&receipt.consumer_id)),
            field("profile-ref", string(&receipt.profile_ref)),
            field("source-revision", string(&receipt.source_revision)),
            field("dataset-ref", string(&receipt.dataset_ref)),
            field("preparation", string(receipt.preparation.as_str())),
            field("class", string(receipt.class.as_str())),
            field("adapters", sequence(receipt.adapters.iter().map(string).collect())),
            field("hardware-cohort", string(&receipt.hardware_cohort)),
            bounds_value(&receipt.bounds),
            field("results", sequence(receipt.results.iter().map(result_value).collect())),
            field(
                "threshold-results",
                sequence(receipt.threshold_results.iter().map(threshold_result_value).collect()),
            ),
            field("unsupported-rows", sequence(receipt.unsupported_rows.iter().map(unsupported_value).collect())),
            field("accepted", boolean(receipt.accepted)),
            field("deletion-authorized", boolean(false)),
            field("release-authorized", boolean(false)),
            non_claims(),
        ]),
    )?;
    debug_assert!(!encoded.bytes.is_empty());
    debug_assert!(!encoded.record_ref.is_empty());
    Ok(encoded)
}

fn result_value(result: &PerfOutcome) -> preserves::IOValue {
    record("result", vec![
        field("operation", string(result.operation.as_str())),
        field("repetition", number(u64::from(result.repetition))),
        field("adapter-ref", string(&result.adapter_ref)),
        field(
            "metrics",
            sequence(
                result
                    .metrics
                    .iter()
                    .map(|metric| record("metric", vec![string(metric.kind.as_str()), number(metric.value)]))
                    .collect(),
            ),
        ),
        field("duration-nanoseconds", optional_number(result.duration_nanoseconds)),
        field("peak-memory-bytes", optional_number(result.peak_memory_bytes)),
        field("snapshot", snapshot_value(result.snapshot.as_ref())),
        field("physical-measurement-independent", boolean(result.physical_measurement_independent)),
    ])
}

fn snapshot_value(snapshot: Option<&PerfSnapshotBinding>) -> preserves::IOValue {
    snapshot.map_or_else(
        || record("none", Vec::new()),
        |snapshot| {
            record("some", vec![record("snapshot", vec![
                field("descriptor-ref", string(&snapshot.descriptor_ref)),
                field("source-revision", string(&snapshot.source_revision)),
                field("completeness-profile", string(&snapshot.completeness_profile)),
                field("memory-bytes", number(snapshot.memory_bytes)),
                field("closure-members", number(snapshot.closure_members)),
                field("semantic-equivalence", boolean(false)),
            ])])
        },
    )
}

fn threshold_value(threshold: &PerfThreshold) -> preserves::IOValue {
    record("threshold", vec![
        field("name", string(&threshold.name)),
        field("metric", string(threshold.metric.as_str())),
        field("maximum", number(threshold.maximum)),
        field(
            "operation",
            threshold
                .operation
                .map_or_else(|| record("all", Vec::new()), |operation| record("one", vec![string(operation.as_str())])),
        ),
    ])
}

fn threshold_result_value(threshold: &PerfThresholdOutcome) -> preserves::IOValue {
    record("threshold-result", vec![
        field("name", string(&threshold.name)),
        field("metric", string(threshold.metric.as_str())),
        field("observed-maximum", number(threshold.observed_maximum)),
        field("admitted-maximum", number(threshold.admitted_maximum)),
        field("passed", boolean(threshold.passed)),
    ])
}

fn unsupported_value(row: &PerfUnsupportedRow) -> preserves::IOValue {
    record("unsupported", vec![
        field("operation", string(row.operation.as_str())),
        field("reason", string(&row.reason)),
    ])
}

fn bounds_value(bounds: &PerfBounds) -> preserves::IOValue {
    record("bounds", vec![
        field("max-operations", number(u64::from(bounds.max_operations))),
        field("max-repetitions", number(u64::from(bounds.max_repetitions))),
        field("max-logical-bytes", number(bounds.max_logical_bytes)),
        field("max-physical-bytes", number(bounds.max_physical_bytes)),
        field("max-objects", number(bounds.max_objects)),
        field("max-pages", number(bounds.max_pages)),
        field("max-references", number(bounds.max_references)),
        field("max-keys", number(bounds.max_keys)),
        field("max-conflicts", number(bounds.max_conflicts)),
        field("max-duration-nanoseconds", number(bounds.max_duration_ns)),
        field("max-peak-memory-bytes", number(bounds.max_peak_memory_bytes)),
    ])
}

fn canonical(kind: &str, value: preserves::IOValue) -> molten_node_host::error::Result<CanonicalSuiteRecord> {
    molten_preserves_shell::keyed_canonical_record(
        molten_preserves_shell::KeyedRecordScope {
            context: WORLD_BENCHMARK_RECORD_CONTEXT,
            kind,
        },
        value,
    )
}

fn require_non_claims(non_claims: &[String]) -> molten_node_host::error::Result<()> {
    if non_claims != perf_non_claims() {
        return Err(molten_node_host::error::Failure::invalid_harness("world benchmark non-claims are incomplete"));
    }
    Ok(())
}

fn non_claims() -> preserves::IOValue {
    field("non-claims", sequence(WORLD_BENCHMARK_NON_CLAIMS.iter().map(string).collect()))
}

fn field(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    record(label, vec![value])
}

fn optional_number(value: Option<u64>) -> preserves::IOValue {
    molten_preserves_shell::optional_u64_value(value)
}

fn boolean(value: bool) -> preserves::IOValue {
    record(if value { "true" } else { "false" }, Vec::new())
}

fn number(value: u64) -> preserves::IOValue {
    molten_preserves_shell::u64_value(value)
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

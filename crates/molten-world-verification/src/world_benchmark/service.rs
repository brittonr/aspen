use molten_core::world_benchmark::*;

use super::*;

pub struct SuitePorts<'a> {
    pub datasets: &'a mut dyn WorldBenchmarkDatasetPort,
    pub operations: &'a mut dyn WorldBenchmarkOperationPort,
    pub resources: &'a mut dyn WorldBenchmarkResourcePort,
    pub snapshots: &'a mut dyn WorldBenchmarkSnapshotPort,
    pub receipts: &'a mut dyn WorldBenchmarkReceiptPort,
}

#[derive(Debug, Clone)]
pub struct SuiteRunOutcome {
    pub plan: PerfPlan,
    pub plan_record: CanonicalSuiteRecord,
    pub preparation: PerfPreparationObservation,
    pub receipt: PerfReceipt,
    pub receipt_record: CanonicalSuiteRecord,
    pub published_receipt_ref: String,
}

// r[impl molten.world_bench.metrics]
// r[impl molten.world_bench.datasets]
// r[impl molten.world_bench.receipt]
pub fn run_suite(
    profile: &PerfSpec,
    current_source_revision: &str,
    consumer_id: String,
    ports: SuitePorts<'_>,
) -> molten_node_host::error::Result<SuiteRunOutcome> {
    let plan = plan_perf(profile, current_source_revision).map_err(core_issues)?;
    let plan_record = canonical_suite_plan(&plan)?;
    let (dataset, preparation) = ports.datasets.prepare(&plan)?;
    let dataset_issues = validate_perf_dataset(profile, &dataset);
    if !dataset_issues.is_empty() {
        return Err(core_issues(dataset_issues));
    }
    let preparation_issues = validate_perf_preparation(&plan, &preparation);
    if !preparation_issues.is_empty() {
        return Err(core_issues(preparation_issues));
    }
    let mut results = Vec::new();
    for repetition in 0..plan.repetitions {
        results.reserve(plan.operations.len());
        for operation in &plan.operations {
            let observation = ports.operations.observe(&plan, &dataset, *operation, repetition)?;
            let resources = ports.resources.observe_resources(*operation, repetition)?;
            let snapshot = ports.snapshots.observe_snapshot(*operation, repetition)?;
            let result = PerfOutcome {
                operation: *operation,
                repetition,
                adapter_ref: observation.adapter_ref,
                metrics: observation.metrics,
                duration_nanoseconds: resources.duration_nanoseconds,
                peak_memory_bytes: resources.peak_memory_bytes,
                snapshot,
                physical_measurement_independent: observation.physical_measurement_independent,
            };
            let issues = validate_perf_outcome(&plan, &result);
            if !issues.is_empty() {
                return Err(core_issues(issues));
            }
            results.push(result);
        }
    }
    let receipt = finalize_perf_voucher(&plan, consumer_id, results, Vec::new()).map_err(core_issues)?;
    let receipt_record = canonical_suite_receipt(&receipt)?;
    let published_receipt_ref = ports.receipts.publish(&receipt_record)?;
    if published_receipt_ref != receipt_record.record_ref {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world benchmark receipt publication substituted the canonical record ref",
        ));
    }
    debug_assert_eq!(published_receipt_ref, receipt_record.record_ref);
    debug_assert!(!receipt_record.bytes.is_empty());
    Ok(SuiteRunOutcome {
        plan,
        plan_record,
        preparation,
        receipt,
        receipt_record,
        published_receipt_ref,
    })
}

fn core_issues(issues: Vec<PerfIssue>) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("world benchmark denied: {issues:?}"))
}

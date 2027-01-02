use molten_core::world_benchmark::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuiteOperationFacts {
    pub adapter_ref: String,
    pub logical_bytes: u64,
    pub physical_bytes_written: u64,
    pub new_objects: u64,
    pub reused_objects: u64,
    pub copied_pages: u64,
    pub mapped_pages: u64,
    pub traversed_references: u64,
    pub compared_keys: u64,
    pub emitted_conflicts: u64,
    pub transferred_bytes: u64,
    pub retained_objects: u64,
    pub planned_deletions: u64,
    pub protected_deletion_candidates: u64,
    pub physical_measurement_independent: bool,
}

// r[impl molten.world_bench.metrics]
// r[impl molten.world_bench.retention]
pub fn instrument_suite_facts(
    operation: PerfOperation,
    facts: &SuiteOperationFacts,
) -> molten_node_host::error::Result<super::OperationObservation> {
    if facts.adapter_ref.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness("world benchmark adapter ref is empty"));
    }
    if !facts.physical_measurement_independent {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world benchmark collapsed logical and physical measurement sources",
        ));
    }
    if operation == PerfOperation::RetentionPlan && facts.protected_deletion_candidates != 0 {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world benchmark retention plan contains a protected deletion candidate",
        ));
    }
    debug_assert!(!facts.adapter_ref.is_empty());
    debug_assert!(facts.physical_measurement_independent);
    Ok(super::OperationObservation {
        adapter_ref: facts.adapter_ref.clone(),
        metrics: complete_perf_metrics(&[
            (PerfMetricKind::LogicalBytes, facts.logical_bytes),
            (PerfMetricKind::PhysicalBytesWritten, facts.physical_bytes_written),
            (PerfMetricKind::NewObjects, facts.new_objects),
            (PerfMetricKind::ReusedObjects, facts.reused_objects),
            (PerfMetricKind::CopiedPages, facts.copied_pages),
            (PerfMetricKind::MappedPages, facts.mapped_pages),
            (PerfMetricKind::TraversedReferences, facts.traversed_references),
            (PerfMetricKind::ComparedKeys, facts.compared_keys),
            (PerfMetricKind::EmittedConflicts, facts.emitted_conflicts),
            (PerfMetricKind::TransferredBytes, facts.transferred_bytes),
            (PerfMetricKind::RetainedObjects, facts.retained_objects),
            (PerfMetricKind::PlannedDeletions, facts.planned_deletions),
        ]),
        physical_measurement_independent: true,
    })
}

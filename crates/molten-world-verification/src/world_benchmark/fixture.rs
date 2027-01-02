use molten_core::world_benchmark::*;

use super::*;

const ROOT_REFERENCE_BYTES: u64 = 64;

#[derive(Debug, Clone)]
pub struct DeterministicSuiteHarness {
    pub dataset: PerfDataset,
    pub preparation: PerfPreparationObservation,
    pub snapshot: Option<PerfSnapshotBinding>,
    pub published_records: Vec<String>,
}

impl WorldBenchmarkDatasetPort for DeterministicSuiteHarness {
    fn prepare(
        &mut self,
        _plan: &PerfPlan,
    ) -> molten_node_host::error::Result<(PerfDataset, PerfPreparationObservation)> {
        Ok((self.dataset.clone(), self.preparation.clone()))
    }
}

impl WorldBenchmarkOperationPort for DeterministicSuiteHarness {
    fn observe(
        &mut self,
        _plan: &PerfPlan,
        dataset: &PerfDataset,
        operation: PerfOperation,
        _repetition: u32,
    ) -> molten_node_host::error::Result<OperationObservation> {
        let facts = harness_facts(dataset, operation)?;
        instrument_suite_facts(operation, &facts)
    }
}

impl WorldBenchmarkResourcePort for DeterministicSuiteHarness {
    fn observe_resources(
        &mut self,
        _operation: PerfOperation,
        _repetition: u32,
    ) -> molten_node_host::error::Result<ResourceObservation> {
        Ok(ResourceObservation {
            duration_nanoseconds: None,
            peak_memory_bytes: None,
        })
    }
}

impl WorldBenchmarkSnapshotPort for DeterministicSuiteHarness {
    fn observe_snapshot(
        &mut self,
        operation: PerfOperation,
        _repetition: u32,
    ) -> molten_node_host::error::Result<Option<PerfSnapshotBinding>> {
        if matches!(operation, PerfOperation::SnapshotShare) {
            self.snapshot.clone().map(Some).ok_or_else(|| {
                molten_node_host::error::Failure::invalid_harness("opaque fixture is missing an exact snapshot binding")
            })
        } else {
            Ok(None)
        }
    }
}

impl WorldBenchmarkReceiptPort for DeterministicSuiteHarness {
    fn publish(&mut self, record: &CanonicalSuiteRecord) -> molten_node_host::error::Result<String> {
        self.published_records.push(record.record_ref.clone());
        Ok(record.record_ref.clone())
    }
}

fn harness_facts(
    dataset: &PerfDataset,
    operation: PerfOperation,
) -> molten_node_host::error::Result<SuiteOperationFacts> {
    let unchanged_objects = dataset.object_count.saturating_sub(dataset.changed_objects);
    let mapped_pages = dataset.page_count.saturating_sub(dataset.changed_objects);
    let snapshot_physical = dataset.changed_objects.checked_mul(dataset.page_size_bytes).ok_or_else(|| {
        molten_node_host::error::Failure::invalid_harness("snapshot fixture physical byte count overflow")
    })?;
    let mut facts = SuiteOperationFacts {
        adapter_ref: "molten-deterministic-world-benchmark-v1".to_string(),
        logical_bytes: 0,
        physical_bytes_written: 0,
        new_objects: 0,
        reused_objects: 0,
        copied_pages: 0,
        mapped_pages: 0,
        traversed_references: 0,
        compared_keys: 0,
        emitted_conflicts: 0,
        transferred_bytes: 0,
        retained_objects: 0,
        planned_deletions: 0,
        protected_deletion_candidates: 0,
        physical_measurement_independent: true,
    };
    match operation {
        PerfOperation::RootBranch => {
            facts.logical_bytes = ROOT_REFERENCE_BYTES;
            facts.physical_bytes_written = ROOT_REFERENCE_BYTES;
            facts.new_objects = 1;
            facts.reused_objects = dataset.object_count;
        }
        PerfOperation::FirstMutation | PerfOperation::RepeatedMutation => {
            facts.logical_bytes = dataset.mutation_bytes;
            facts.physical_bytes_written = dataset.mutation_bytes;
            facts.new_objects = dataset.changed_objects;
            facts.reused_objects = unchanged_objects;
            facts.compared_keys = dataset.key_count;
        }
        PerfOperation::Diff | PerfOperation::MergePlan => {
            facts.traversed_references = dataset.object_count;
            facts.compared_keys = dataset.key_count;
        }
        PerfOperation::CapsuleExport => {
            facts.logical_bytes = dataset.logical_bytes;
            facts.physical_bytes_written = dataset.logical_bytes;
            facts.traversed_references = dataset.object_count;
        }
        PerfOperation::Replication => {
            facts.logical_bytes = dataset.logical_bytes;
            facts.reused_objects = unchanged_objects;
            facts.transferred_bytes = dataset.mutation_bytes;
        }
        PerfOperation::RetentionPlan => {
            facts.traversed_references = dataset.object_count;
            facts.retained_objects = dataset.object_count;
        }
        PerfOperation::SnapshotShare => {
            facts.logical_bytes = dataset.logical_bytes;
            facts.physical_bytes_written = snapshot_physical;
            facts.copied_pages = dataset.changed_objects;
            facts.mapped_pages = mapped_pages;
        }
    }
    debug_assert!(facts.physical_measurement_independent);
    debug_assert!(!facts.adapter_ref.is_empty());
    Ok(facts)
}

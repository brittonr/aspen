use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) const SOURCE_REVISION: &str = "58185205ffc69ab3f7dc6cc04388885e7d43f562";
pub(super) const OTHER_REVISION: &str = "68185205ffc69ab3f7dc6cc04388885e7d43f562";
pub(super) const REPETITIONS: u32 = 2;
pub(super) const LOGICAL_BYTES: u64 = 4_096;
pub(super) const PHYSICAL_BYTES: u64 = 512;
pub(super) const OBJECTS: u64 = 8;
pub(super) const PAGES: u64 = 16;
pub(super) const KEYS: u64 = 32;

pub(super) fn reference(seed: char) -> String {
    format!("blake3:{}", seed.to_string().repeat(64))
}

pub(super) fn logical_profile() -> PerfSpec {
    PerfSpec {
        schema: WORLD_BENCHMARK_PROFILE_SCHEMA.to_string(),
        profile_ref: reference('a'),
        source_revision: SOURCE_REVISION.to_string(),
        dataset_ref: reference('b'),
        preparation: PerfPreparation::Cold,
        class: PerfClass::Logical,
        adapters: vec!["molten-memory-fixture-v1".to_string()],
        operations: vec![
            PerfOperation::RootBranch,
            PerfOperation::FirstMutation,
            PerfOperation::RepeatedMutation,
            PerfOperation::Diff,
            PerfOperation::MergePlan,
            PerfOperation::CapsuleExport,
            PerfOperation::Replication,
            PerfOperation::RetentionPlan,
        ],
        bounds: PerfBounds {
            max_operations: 8,
            max_repetitions: REPETITIONS,
            max_logical_bytes: LOGICAL_BYTES,
            max_physical_bytes: LOGICAL_BYTES,
            max_objects: 64,
            max_pages: 64,
            max_references: 128,
            max_keys: 128,
            max_conflicts: 16,
            max_duration_ns: 1_000_000,
            max_peak_memory_bytes: 1_048_576,
        },
        repetitions: REPETITIONS,
        hardware_cohort: "fixture-host-v1".to_string(),
        thresholds: vec![PerfThreshold {
            name: "physical-write-ceiling".to_string(),
            metric: PerfMetricKind::PhysicalBytesWritten,
            maximum: LOGICAL_BYTES,
            operation: None,
        }],
    }
}

pub(super) fn opaque_profile() -> PerfSpec {
    let mut profile = logical_profile();
    profile.profile_ref = reference('c');
    profile.class = PerfClass::OpaqueExactSnapshot;
    profile.operations = vec![PerfOperation::SnapshotShare];
    profile.bounds.max_operations = 1;
    profile
}

pub(super) fn dataset(profile: &PerfSpec) -> PerfDataset {
    PerfDataset {
        dataset_ref: profile.dataset_ref.clone(),
        source_revision: profile.source_revision.clone(),
        shape: PerfDatasetShape::Synthetic,
        preparation: profile.preparation,
        logical_bytes: LOGICAL_BYTES,
        object_count: OBJECTS,
        preexisting_objects: 0,
        changed_objects: 1,
        mutation_bytes: PHYSICAL_BYTES,
        key_count: KEYS,
        page_count: PAGES,
        page_size_bytes: 256,
    }
}

pub(super) fn results(plan: &PerfPlan) -> Vec<PerfOutcome> {
    let repetition_count = usize::try_from(plan.repetitions).expect("bounded repetition count");
    let expected_results = plan.operations.len().checked_mul(repetition_count).expect("bounded result count");
    assert!(expected_results <= MAX_WORLD_BENCHMARK_RESULTS);
    let mut results = Vec::with_capacity(expected_results);
    for repetition in 0..plan.repetitions {
        for operation in &plan.operations {
            let snapshot = (*operation == PerfOperation::SnapshotShare).then(|| PerfSnapshotBinding {
                descriptor_ref: reference('d'),
                source_revision: CHAOSCONTROL_SNAPSHOT_REVISION.to_string(),
                completeness_profile: CHAOSCONTROL_SNAPSHOT_PROFILE.to_string(),
                memory_bytes: LOGICAL_BYTES,
                closure_members: 1,
            });
            results.push(PerfOutcome {
                operation: *operation,
                repetition,
                adapter_ref: plan.adapters[0].clone(),
                metrics: complete_perf_metrics(&[
                    (PerfMetricKind::LogicalBytes, LOGICAL_BYTES),
                    (PerfMetricKind::PhysicalBytesWritten, PHYSICAL_BYTES),
                    (PerfMetricKind::NewObjects, 1),
                    (PerfMetricKind::ReusedObjects, OBJECTS - 1),
                    (PerfMetricKind::CopiedPages, 1),
                    (PerfMetricKind::MappedPages, PAGES - 1),
                    (PerfMetricKind::TraversedReferences, OBJECTS),
                    (PerfMetricKind::ComparedKeys, KEYS),
                    (PerfMetricKind::TransferredBytes, PHYSICAL_BYTES),
                    (PerfMetricKind::RetainedObjects, OBJECTS),
                ]),
                duration_nanoseconds: Some(1_000),
                peak_memory_bytes: Some(LOGICAL_BYTES),
                snapshot,
                physical_measurement_independent: true,
            });
        }
    }
    assert_eq!(results.len(), expected_results);
    results
}

pub(super) fn accepted_receipt(consumer: &str) -> PerfReceipt {
    let profile = logical_profile();
    let plan = plan_perf(&profile, SOURCE_REVISION).expect("plan");
    finalize_perf_voucher(&plan, consumer.to_string(), results(&plan), Vec::new()).expect("receipt")
}

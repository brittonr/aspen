use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const FIXED_OPERATION_ISSUE_COUNT: usize = 3;
const FIXED_ADAPTER_ISSUE_COUNT: usize = 2;
const ISSUES_PER_ADAPTER: usize = 2;
const FIXED_THRESHOLD_ISSUE_COUNT: usize = 1;
const ISSUES_PER_THRESHOLD: usize = 3;
const MAX_OPERATION_ISSUES: usize = MAX_WORLD_BENCHMARK_OPERATIONS + FIXED_OPERATION_ISSUE_COUNT;
const MAX_ADAPTER_ISSUES: usize = MAX_WORLD_BENCHMARK_ADAPTERS * ISSUES_PER_ADAPTER + FIXED_ADAPTER_ISSUE_COUNT;
const MAX_THRESHOLD_ISSUES: usize = MAX_WORLD_BENCHMARK_THRESHOLDS * ISSUES_PER_THRESHOLD + FIXED_THRESHOLD_ISSUE_COUNT;

pub fn validate_perf_spec(profile: &PerfSpec, current_source_revision: &str) -> Vec<PerfIssue> {
    let mut issues = Vec::new();
    if profile.schema != WORLD_BENCHMARK_PROFILE_SCHEMA {
        issues.push(PerfIssue::SchemaMismatch);
    }
    if !super::valid_reference(&profile.profile_ref) {
        issues.push(PerfIssue::InvalidReference("profile_ref"));
    }
    if !super::valid_reference(&profile.dataset_ref) {
        issues.push(PerfIssue::InvalidReference("dataset_ref"));
    }
    if !super::valid_revision(&profile.source_revision) {
        issues.push(PerfIssue::InvalidRevision);
    } else if profile.source_revision != current_source_revision {
        issues.push(PerfIssue::StaleRevision);
    }
    if profile.preparation == PerfPreparation::Unknown {
        issues.push(PerfIssue::UnknownPreparation);
    }
    issues.extend(validate_operations(profile));
    issues.extend(validate_adapters(profile));
    issues.extend(validate_bounds(profile));
    issues.extend(validate_thresholds(profile));
    if profile.hardware_cohort.is_empty() || profile.hardware_cohort.len() > MAX_WORLD_BENCHMARK_TEXT_BYTES {
        issues.push(PerfIssue::InvalidHardwareCohort);
    }
    debug_assert!(profile.schema == WORLD_BENCHMARK_PROFILE_SCHEMA || !issues.is_empty());
    debug_assert!(profile.preparation != PerfPreparation::Unknown || !issues.is_empty());
    super::sorted_issues(issues)
}

pub fn validate_perf_dataset(profile: &PerfSpec, dataset: &PerfDataset) -> Vec<PerfIssue> {
    let mut issues = Vec::new();
    if dataset.dataset_ref != profile.dataset_ref || dataset.source_revision != profile.source_revision {
        issues.push(PerfIssue::DatasetMismatch);
    }
    if dataset.preparation == PerfPreparation::Unknown {
        issues.push(PerfIssue::UnknownPreparation);
    } else if dataset.preparation != profile.preparation {
        issues.push(PerfIssue::PreparationDrift);
    }
    if dataset.preexisting_objects > dataset.object_count || dataset.changed_objects > dataset.object_count {
        issues.push(PerfIssue::DatasetBoundsExceeded("object_counts"));
    }
    if dataset.mutation_bytes > dataset.logical_bytes {
        issues.push(PerfIssue::DatasetBoundsExceeded("mutation_bytes"));
    }
    if dataset.logical_bytes > profile.bounds.max_logical_bytes {
        issues.push(PerfIssue::DatasetBoundsExceeded("logical_bytes"));
    }
    if dataset.object_count > profile.bounds.max_objects {
        issues.push(PerfIssue::DatasetBoundsExceeded("object_count"));
    }
    if dataset.key_count > profile.bounds.max_keys {
        issues.push(PerfIssue::DatasetBoundsExceeded("key_count"));
    }
    if dataset.page_count > profile.bounds.max_pages {
        issues.push(PerfIssue::DatasetBoundsExceeded("page_count"));
    }
    if dataset.page_count.checked_mul(dataset.page_size_bytes).is_none() {
        issues.push(PerfIssue::DatasetBoundsExceeded("page_bytes_overflow"));
    }
    debug_assert!(dataset.dataset_ref == profile.dataset_ref || !issues.is_empty());
    debug_assert!(dataset.mutation_bytes <= dataset.logical_bytes || !issues.is_empty());
    super::sorted_issues(issues)
}

fn validate_operations(profile: &PerfSpec) -> Vec<PerfIssue> {
    let mut issues = Vec::with_capacity(MAX_OPERATION_ISSUES);
    if profile.operations.is_empty() {
        issues.push(PerfIssue::EmptyOperations);
    }
    if profile.operations.len() > MAX_WORLD_BENCHMARK_OPERATIONS
        || u32::try_from(profile.operations.len()).is_err()
        || u32::try_from(profile.operations.len()).is_ok_and(|count| count > profile.bounds.max_operations)
    {
        issues.push(PerfIssue::OperationLimitExceeded);
    }
    let bounded_operations =
        profile.operations.iter().take(MAX_WORLD_BENCHMARK_OPERATIONS).copied().collect::<Vec<_>>();
    let unique = bounded_operations.iter().copied().collect::<alloc::collections::BTreeSet<_>>();
    if unique.len() != bounded_operations.len() {
        issues.push(PerfIssue::OperationLimitExceeded);
    }
    for operation in &bounded_operations {
        let is_mismatch = match profile.class {
            PerfClass::Logical => *operation == PerfOperation::SnapshotShare,
            PerfClass::OpaqueExactSnapshot => *operation != PerfOperation::SnapshotShare,
        };
        if is_mismatch {
            issues.push(PerfIssue::OperationClassMismatch(operation.as_str()));
        }
    }
    debug_assert!(bounded_operations.len() <= MAX_WORLD_BENCHMARK_OPERATIONS);
    debug_assert!(unique.len() <= bounded_operations.len());
    issues
}

fn validate_adapters(profile: &PerfSpec) -> Vec<PerfIssue> {
    let mut issues = Vec::with_capacity(MAX_ADAPTER_ISSUES);
    if profile.adapters.is_empty() {
        issues.push(PerfIssue::EmptyAdapters);
    }
    if profile.adapters.len() > MAX_WORLD_BENCHMARK_ADAPTERS {
        issues.push(PerfIssue::AdapterLimitExceeded);
    }
    let mut unique = alloc::collections::BTreeSet::new();
    for adapter in profile.adapters.iter().take(MAX_WORLD_BENCHMARK_ADAPTERS) {
        if adapter.is_empty() || adapter.len() > MAX_WORLD_BENCHMARK_TEXT_BYTES {
            issues.push(PerfIssue::InvalidAdapter(adapter.clone()));
        }
        if !unique.insert(adapter) {
            issues.push(PerfIssue::DuplicateAdapter(adapter.clone()));
        }
    }
    issues
}

fn validate_bounds(profile: &PerfSpec) -> Vec<PerfIssue> {
    let mut issues = Vec::new();
    if profile.repetitions == 0
        || profile.repetitions > MAX_WORLD_BENCHMARK_REPETITIONS
        || profile.repetitions > profile.bounds.max_repetitions
    {
        issues.push(PerfIssue::RepetitionLimitExceeded);
    }
    let bounds = &profile.bounds;
    let has_zero_bound = [
        bounds.max_operations == 0,
        bounds.max_repetitions == 0,
        bounds.max_logical_bytes == 0,
        bounds.max_physical_bytes == 0,
        bounds.max_objects == 0,
        bounds.max_pages == 0,
        bounds.max_references == 0,
        bounds.max_keys == 0,
        bounds.max_duration_ns == 0,
        bounds.max_peak_memory_bytes == 0,
    ]
    .contains(&true);
    if has_zero_bound {
        issues.push(PerfIssue::DatasetBoundsExceeded("zero_bound"));
    }
    debug_assert!(!has_zero_bound || !issues.is_empty());
    debug_assert!(profile.repetitions > 0 || !issues.is_empty());
    issues
}

fn validate_thresholds(profile: &PerfSpec) -> Vec<PerfIssue> {
    let mut issues = Vec::with_capacity(MAX_THRESHOLD_ISSUES);
    if profile.thresholds.len() > MAX_WORLD_BENCHMARK_THRESHOLDS {
        issues.push(PerfIssue::ThresholdLimitExceeded);
    }
    let mut names = alloc::collections::BTreeSet::new();
    for threshold in profile.thresholds.iter().take(MAX_WORLD_BENCHMARK_THRESHOLDS) {
        if threshold.name.is_empty() || threshold.name.len() > MAX_WORLD_BENCHMARK_TEXT_BYTES {
            issues.push(PerfIssue::InvalidThreshold(threshold.name.clone()));
        }
        if !names.insert(&threshold.name) {
            issues.push(PerfIssue::DuplicateThreshold(threshold.name.clone()));
        }
        if threshold.operation.is_some_and(|operation| !profile.operations.contains(&operation)) {
            issues.push(PerfIssue::InvalidThreshold(threshold.name.clone()));
        }
    }
    issues
}

use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const ISSUES_PER_METRIC: usize = 3;
const MAX_METRIC_ISSUES: usize = WORLD_BENCHMARK_METRIC_COUNT * ISSUES_PER_METRIC;

pub fn complete_perf_metrics(values: &[(PerfMetricKind, u64)]) -> Vec<PerfMetric> {
    let supplied = values.iter().copied().collect::<alloc::collections::BTreeMap<_, _>>();
    PerfMetricKind::ALL
        .into_iter()
        .map(|kind| PerfMetric {
            kind,
            value: supplied.get(&kind).copied().unwrap_or_default(),
        })
        .collect()
}

pub fn validate_perf_preparation(plan: &PerfPlan, observation: &PerfPreparationObservation) -> Vec<PerfIssue> {
    let mut issues = Vec::new();
    if observation.dataset_ref != plan.dataset_ref || observation.source_revision != plan.source_revision {
        issues.push(PerfIssue::DatasetMismatch);
    }
    if observation.preparation == PerfPreparation::Unknown {
        issues.push(PerfIssue::UnknownPreparation);
    } else if observation.preparation != plan.preparation {
        issues.push(PerfIssue::PreparationDrift);
    }
    if plan.preparation == PerfPreparation::Cold && observation.prior_objects_available {
        issues.push(PerfIssue::HiddenPrepopulation);
    }
    if !super::valid_reference(&observation.preparation_ref) {
        issues.push(PerfIssue::InvalidReference("preparation_ref"));
    }
    super::sorted_issues(issues)
}

pub fn validate_perf_outcome(plan: &PerfPlan, result: &PerfOutcome) -> Vec<PerfIssue> {
    let mut issues = Vec::new();
    if !plan.operations.contains(&result.operation) {
        issues.push(PerfIssue::UnexpectedOperation(result.operation.as_str()));
    }
    if result.repetition >= plan.repetitions {
        issues.push(PerfIssue::InvalidRepetition);
    }
    if !plan.adapters.contains(&result.adapter_ref) {
        issues.push(PerfIssue::InvalidAdapter(result.adapter_ref.clone()));
    }
    issues.extend(validate_metrics(&plan.bounds, result));
    if !result.physical_measurement_independent {
        issues.push(PerfIssue::PhysicalMeasurementCollapsed);
    }
    issues.extend(validate_resources(&plan.bounds, result));
    issues.extend(validate_snapshot(plan, result));
    super::sorted_issues(issues)
}

fn validate_metrics(bounds: &PerfBounds, result: &PerfOutcome) -> Vec<PerfIssue> {
    if result.metrics.len() > WORLD_BENCHMARK_METRIC_COUNT {
        return vec![PerfIssue::ResultLimitExceeded];
    }
    let mut issues = Vec::with_capacity(MAX_METRIC_ISSUES);
    let mut present = alloc::collections::BTreeSet::new();
    for metric in &result.metrics {
        if !present.insert(metric.kind) {
            issues.push(PerfIssue::DuplicateMetric(super::metric_name(metric.kind)));
        }
        let maximum = metric_bound(bounds, metric.kind);
        if metric.value > maximum {
            issues.push(PerfIssue::MetricBoundExceeded(super::metric_name(metric.kind)));
        }
    }
    for kind in PerfMetricKind::ALL {
        if !present.contains(&kind) {
            issues.push(PerfIssue::MissingMetric(super::metric_name(kind)));
        }
    }
    debug_assert!(result.metrics.len() <= WORLD_BENCHMARK_METRIC_COUNT);
    debug_assert!(present.len() <= result.metrics.len());
    issues
}

const fn metric_bound(bounds: &PerfBounds, kind: PerfMetricKind) -> u64 {
    match kind {
        PerfMetricKind::LogicalBytes => bounds.max_logical_bytes,
        PerfMetricKind::PhysicalBytesWritten | PerfMetricKind::TransferredBytes => bounds.max_physical_bytes,
        PerfMetricKind::NewObjects
        | PerfMetricKind::ReusedObjects
        | PerfMetricKind::RetainedObjects
        | PerfMetricKind::PlannedDeletions => bounds.max_objects,
        PerfMetricKind::CopiedPages | PerfMetricKind::MappedPages => bounds.max_pages,
        PerfMetricKind::TraversedReferences => bounds.max_references,
        PerfMetricKind::ComparedKeys => bounds.max_keys,
        PerfMetricKind::EmittedConflicts => bounds.max_conflicts,
    }
}

fn validate_resources(bounds: &PerfBounds, result: &PerfOutcome) -> Vec<PerfIssue> {
    let mut issues = Vec::new();
    if result.duration_nanoseconds.is_some_and(|value| value > bounds.max_duration_ns) {
        issues.push(PerfIssue::MetricBoundExceeded("duration_nanoseconds"));
    }
    if result.peak_memory_bytes.is_some_and(|value| value > bounds.max_peak_memory_bytes) {
        issues.push(PerfIssue::MetricBoundExceeded("peak_memory_bytes"));
    }
    issues
}

fn validate_snapshot(plan: &PerfPlan, result: &PerfOutcome) -> Vec<PerfIssue> {
    let mut issues = Vec::new();
    match plan.class {
        PerfClass::Logical => {
            if result.snapshot.is_some() {
                issues.push(PerfIssue::SnapshotBindingUnexpected);
            }
        }
        PerfClass::OpaqueExactSnapshot => match result.snapshot.as_ref() {
            None => issues.push(PerfIssue::SnapshotBindingMissing),
            Some(snapshot) => {
                if snapshot.source_revision != CHAOSCONTROL_SNAPSHOT_REVISION {
                    issues.push(PerfIssue::SnapshotRevisionMismatch);
                }
                if snapshot.completeness_profile != CHAOSCONTROL_SNAPSHOT_PROFILE {
                    issues.push(PerfIssue::SnapshotProfileMismatch);
                }
                if !super::valid_reference(&snapshot.descriptor_ref) {
                    issues.push(PerfIssue::SnapshotDescriptorInvalid);
                }
            }
        },
    }
    debug_assert!(plan.class != PerfClass::Logical || result.snapshot.is_none() || !issues.is_empty());
    debug_assert!(plan.class != PerfClass::OpaqueExactSnapshot || result.snapshot.is_some() || !issues.is_empty());
    issues
}

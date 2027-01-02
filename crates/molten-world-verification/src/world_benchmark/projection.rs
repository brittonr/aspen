use molten_core::world_benchmark::*;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct InputView {
    profile: ProfileView,
    dataset: DatasetView,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileView {
    schema: String,
    profile_ref: String,
    source_revision: String,
    dataset_ref: String,
    preparation: String,
    class: String,
    adapters: Vec<String>,
    operations: Vec<String>,
    bounds: BoundsView,
    repetitions: u32,
    hardware_cohort: String,
    thresholds: Vec<ThresholdView>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BoundsView {
    max_operations: u32,
    max_repetitions: u32,
    max_logical_bytes: u64,
    max_physical_bytes: u64,
    max_objects: u64,
    max_pages: u64,
    max_references: u64,
    max_keys: u64,
    max_conflicts: u64,
    #[serde(rename = "max_duration_nanoseconds")]
    max_duration_ns: u64,
    max_peak_memory_bytes: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ThresholdView {
    name: String,
    metric: String,
    maximum: u64,
    operation: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DatasetView {
    dataset_ref: String,
    source_revision: String,
    shape: String,
    preparation: String,
    logical_bytes: u64,
    object_count: u64,
    preexisting_objects: u64,
    changed_objects: u64,
    mutation_bytes: u64,
    key_count: u64,
    page_count: u64,
    page_size_bytes: u64,
}

// r[impl molten.world_bench.profile]
pub fn decode_suite_input(
    bytes: &[u8],
    current_source_revision: &str,
) -> molten_node_host::error::Result<(PerfSpec, PerfDataset)> {
    let input: InputView = serde_json::from_slice(bytes).map_err(|error| {
        molten_node_host::error::Failure::invalid_harness(format!("world benchmark projection is invalid: {error}"))
    })?;
    let profile = project_profile(input.profile)?;
    let dataset = project_dataset(input.dataset)?;
    let profile_issues = validate_perf_spec(&profile, current_source_revision);
    if !profile_issues.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "world benchmark profile projection denied: {profile_issues:?}"
        )));
    }
    let dataset_issues = validate_perf_dataset(&profile, &dataset);
    if !dataset_issues.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "world benchmark dataset projection denied: {dataset_issues:?}"
        )));
    }
    debug_assert!(profile_issues.is_empty());
    debug_assert!(dataset_issues.is_empty());
    Ok((profile, dataset))
}

fn project_profile(profile: ProfileView) -> molten_node_host::error::Result<PerfSpec> {
    Ok(PerfSpec {
        schema: profile.schema,
        profile_ref: profile.profile_ref,
        source_revision: profile.source_revision,
        dataset_ref: profile.dataset_ref,
        preparation: preparation(&profile.preparation)?,
        class: class(&profile.class)?,
        adapters: profile.adapters,
        operations: profile
            .operations
            .iter()
            .map(|value| operation(value))
            .collect::<molten_node_host::error::Result<Vec<_>>>()?,
        bounds: PerfBounds {
            max_operations: profile.bounds.max_operations,
            max_repetitions: profile.bounds.max_repetitions,
            max_logical_bytes: profile.bounds.max_logical_bytes,
            max_physical_bytes: profile.bounds.max_physical_bytes,
            max_objects: profile.bounds.max_objects,
            max_pages: profile.bounds.max_pages,
            max_references: profile.bounds.max_references,
            max_keys: profile.bounds.max_keys,
            max_conflicts: profile.bounds.max_conflicts,
            max_duration_ns: profile.bounds.max_duration_ns,
            max_peak_memory_bytes: profile.bounds.max_peak_memory_bytes,
        },
        repetitions: profile.repetitions,
        hardware_cohort: profile.hardware_cohort,
        thresholds: profile
            .thresholds
            .into_iter()
            .map(|threshold| {
                Ok(PerfThreshold {
                    name: threshold.name,
                    metric: metric(&threshold.metric)?,
                    maximum: threshold.maximum,
                    operation: if threshold.operation == "all" {
                        None
                    } else {
                        Some(operation(&threshold.operation)?)
                    },
                })
            })
            .collect::<molten_node_host::error::Result<Vec<_>>>()?,
    })
}

fn project_dataset(dataset: DatasetView) -> molten_node_host::error::Result<PerfDataset> {
    Ok(PerfDataset {
        dataset_ref: dataset.dataset_ref,
        source_revision: dataset.source_revision,
        shape: match dataset.shape.as_str() {
            "synthetic" => PerfDatasetShape::Synthetic,
            "downstream-shaped" => PerfDatasetShape::DownstreamShaped,
            _ => {
                return Err(invalid_value(InvalidValueContext {
                    kind: "dataset shape",
                    value: &dataset.shape,
                }));
            }
        },
        preparation: preparation(&dataset.preparation)?,
        logical_bytes: dataset.logical_bytes,
        object_count: dataset.object_count,
        preexisting_objects: dataset.preexisting_objects,
        changed_objects: dataset.changed_objects,
        mutation_bytes: dataset.mutation_bytes,
        key_count: dataset.key_count,
        page_count: dataset.page_count,
        page_size_bytes: dataset.page_size_bytes,
    })
}

fn preparation(value: &str) -> molten_node_host::error::Result<PerfPreparation> {
    match value {
        "cold" => Ok(PerfPreparation::Cold),
        "declared-warm" => Ok(PerfPreparation::DeclaredWarm),
        _ => Err(invalid_value(InvalidValueContext {
            kind: "preparation",
            value,
        })),
    }
}

fn class(value: &str) -> molten_node_host::error::Result<PerfClass> {
    match value {
        "logical" => Ok(PerfClass::Logical),
        "opaque-exact-snapshot" => Ok(PerfClass::OpaqueExactSnapshot),
        _ => Err(invalid_value(InvalidValueContext { kind: "class", value })),
    }
}

fn operation(value: &str) -> molten_node_host::error::Result<PerfOperation> {
    match value {
        "root-branch" => Ok(PerfOperation::RootBranch),
        "first-mutation" => Ok(PerfOperation::FirstMutation),
        "repeated-mutation" => Ok(PerfOperation::RepeatedMutation),
        "diff" => Ok(PerfOperation::Diff),
        "merge-plan" => Ok(PerfOperation::MergePlan),
        "capsule-export" => Ok(PerfOperation::CapsuleExport),
        "replication" => Ok(PerfOperation::Replication),
        "retention-plan" => Ok(PerfOperation::RetentionPlan),
        "snapshot-share" => Ok(PerfOperation::SnapshotShare),
        _ => Err(invalid_value(InvalidValueContext {
            kind: "operation",
            value,
        })),
    }
}

fn metric(value: &str) -> molten_node_host::error::Result<PerfMetricKind> {
    PerfMetricKind::ALL
        .into_iter()
        .find(|kind| kind.as_str() == value)
        .ok_or_else(|| invalid_value(InvalidValueContext { kind: "metric", value }))
}

struct InvalidValueContext<'a> {
    kind: &'a str,
    value: &'a str,
}

fn invalid_value(context: InvalidValueContext<'_>) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!(
        "unknown world benchmark {}: {}",
        context.kind, context.value
    ))
}

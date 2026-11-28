//! Plans, profiles, and fusion previews of a parsed graph under its admitted output request.

pub const JOB_CACHE_OPERATION: &str = "job-stage";

type Analysis<'a, V> = molten_job_dag_core::estimates::AnalysisInput<'a, V, super::IoValue>;

fn denied(error: molten_job_dag_core::denial::JobDagError) -> super::MoltenError {
    super::convert::denied(error)
}

pub fn plan_job_dag(dag: &super::JobDag, output_request: Option<&super::IoValue>) -> super::Result<super::JobPlan> {
    super::validate_selected_current(dag)?;
    let request = super::framing::request_for_dag(dag, output_request)?;
    let analysis = Analysis { dag, request: &request };
    let plan = molten_job_dag_core::estimates::plan_job_dag(analysis, &super::ports::Trellis).map_err(denied)?;
    plan.map_values(&mut super::convert::shell)
}

/// Stage cache entries under `cache_root`; none without a cache.
fn cache_entry_count(cache_root: Option<&super::FilePath>) -> super::Result<u64> {
    let Some(cache_root) = cache_root else {
        return Ok(0);
    };
    let filter = crate::eval_cache::ListFilter {
        operation: Some(JOB_CACHE_OPERATION.to_string()),
        ..crate::eval_cache::ListFilter::default()
    };
    let entries = crate::eval_cache::list(cache_root, &filter)?.len();
    super::fields::usize_to_u64(entries, "job cache entry count")
}

pub fn profile_job_dag(
    dag: &super::JobDag,
    output_request: Option<&super::IoValue>,
    cache_root: Option<&super::FilePath>,
) -> super::Result<super::JobProfile> {
    let request = super::framing::request_for_dag(dag, output_request)?;
    // The topology refusal precedes any eval-cache failure, as it did before the kernel existed.
    super::topology::trellis_execution_plan(&dag.nodes, &dag.edges)?;
    let packed = super::topology::packed_dag(dag)?;
    let cache_entries = cache_entry_count(cache_root)?;
    let analysis = Analysis {
        dag: &packed,
        request: &request,
    };
    let profile = molten_job_dag_core::estimates::profile_job_dag(analysis, cache_entries, &super::ports::Trellis)
        .map_err(denied)?;
    profile.map_values(&mut super::convert::shell)
}

pub fn fusion_preview_job_dag(
    dag: &super::JobDag,
    output_request: Option<&super::IoValue>,
) -> super::Result<super::JobFusionPreview> {
    let request = super::framing::request_for_dag(dag, output_request)?;
    let analysis = Analysis { dag, request: &request };
    let preview =
        molten_job_dag_core::estimates::fusion_preview_job_dag(analysis, &super::ports::Trellis).map_err(denied)?;
    preview.map_values(&mut super::convert::shell)
}

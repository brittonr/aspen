//! Transport-neutral sync plans: the source graph's explicit dependency-closure roots, the source
//! closure, the closure refs the target registry lacks, and the dependency-first install order.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobSyncPlan {
    pub plan_ref: String,
    pub request: super::JobSyncRequest,
    pub root_refs: Vec<String>,
    pub closure_refs: Vec<String>,
    pub missing_refs: Vec<String>,
    pub value: super::IoValue,
    pub receipt_value: super::IoValue,
}

const SYNC_PLAN_CHECKS: [(&str, &str); 3] = [
    ("dependency-closure", "pass"),
    ("missing-set-computed", "pass"),
    ("no-execution", "pass"),
];

/// The closure refs `target_registry` cannot read, in closure order.
fn target_missing_refs(target_registry: &super::FilePath, closure_refs: &[String]) -> super::Result<Vec<String>> {
    let mut missing_refs = Vec::new();
    for artifact_ref in closure_refs {
        if crate::artifacts::read_artifact(target_registry, artifact_ref).is_err() {
            super::fields::push_bounded(
                &mut missing_refs,
                artifact_ref.clone(),
                super::fields::MAX_JOB_REFS,
                "job sync missing refs",
            )?;
        }
    }
    Ok(missing_refs)
}

/// The analysis receipt binding the sync plan `plan_ref` to its request.
fn plan_receipt_value(request: &super::JobSyncRequest, plan_ref: &str) -> super::Result<super::IoValue> {
    let receipt = molten_job_dag_core::estimates::analysis_receipt_value(
        molten_job_dag_core::estimates::AnalysisReceiptValueInput {
            label: "job-sync-receipt-v1",
            schema: molten_preserves_core::schema::JOB_SYNC_RECEIPT_SCHEMA,
            operation: "sync-plan",
            job_ref: &request.job_ref,
            request_ref: &request.request_ref,
            artifact_ref: plan_ref,
            diagnostics: &[],
            checks: &SYNC_PLAN_CHECKS,
        },
    )
    .map_err(super::convert::denied)?;
    super::convert::shell(receipt)
}

pub fn sync_plan_value(
    source_registry: &super::FilePath,
    target_registry: &super::FilePath,
    request_value: &super::IoValue,
) -> super::Result<JobSyncPlan> {
    let request = super::parse_job_sync_request_value(request_value)?;
    let dag = super::read_job_dag(source_registry, &request.job_ref)?;
    let roots = sync_roots(source_registry, &dag, &request)?;
    let closure = crate::artifacts::dependency_closure(source_registry, &roots)?;
    if !closure.missing_refs.is_empty() {
        return Err(super::MoltenError::invalid_harness(format!(
            "job sync source dependency closure missing refs: {}",
            closure.missing_refs.join(",")
        )));
    }
    let missing_refs = target_missing_refs(target_registry, &closure.closure_refs)?;
    let value = super::convert::shell(molten_job_dag_core::outcomes::job_sync_plan_value(
        molten_job_dag_core::outcomes::SyncPlanValueInput {
            request: &request,
            root_refs: &roots,
            closure_refs: &closure.closure_refs,
            missing_refs: &missing_refs,
        },
    ))?;
    let plan_ref = crate::preserves_rail::canonical_hash(&value)?;
    let receipt_value = plan_receipt_value(&request, &plan_ref)?;
    Ok(JobSyncPlan {
        plan_ref,
        request,
        root_refs: roots,
        closure_refs: closure.closure_refs,
        missing_refs,
        value,
        receipt_value,
    })
}

/// The job artifact and the stage artifacts of the requested stages (every stage when none is
/// requested), sorted and distinct.
fn sync_roots(
    source_registry: &super::FilePath,
    dag: &super::JobDag,
    request: &super::JobSyncRequest,
) -> super::Result<Vec<String>> {
    let mut roots = vec![super::job_artifact_ref(source_registry, &dag.job_ref)?];
    let selected = request.stage_ids.iter().cloned().collect::<super::OrderedSet<_>>();
    for node in &dag.nodes {
        let is_selected = selected.is_empty() || selected.contains(&node.id);
        if is_selected && let Some(stage_artifact_ref) = node.stage_artifact_ref.as_ref() {
            super::fields::push_bounded(
                &mut roots,
                stage_artifact_ref.clone(),
                super::fields::MAX_JOB_REFS,
                "job sync roots",
            )?;
        }
    }
    roots.sort();
    roots.dedup();
    Ok(roots)
}

/// The source closure of `roots` with every dependency before its dependents.
pub(super) fn sync_install_order(source_registry: &super::FilePath, roots: &[String]) -> super::Result<Vec<String>> {
    let mut visited = super::OrderedSet::new();
    let mut order = Vec::new();
    for root in roots {
        visit_install_order(source_registry, root, &mut visited, &mut order)?;
    }
    Ok(order)
}

/// Push an exit frame for `current_ref`, then its dependencies in reverse so the first dependency
/// is visited first.
fn push_install_frames(
    source_registry: &super::FilePath,
    current_ref: String,
    pending: &mut impl crate::bounded::VecSink<(String, bool)>,
) -> super::Result<()> {
    let artifact = crate::artifacts::read_artifact(source_registry, &current_ref)?;
    super::fields::push_bounded(pending, (current_ref, true), super::fields::MAX_JOB_REFS, INSTALL_FRAMES)?;
    for dependency_ref in artifact.dependency_refs.iter().rev() {
        super::fields::push_bounded(
            pending,
            (dependency_ref.clone(), false),
            super::fields::MAX_JOB_REFS,
            INSTALL_FRAMES,
        )?;
    }
    Ok(())
}

const INSTALL_FRAMES: &str = "job sync install order frames";
const ARTIFACT_REF_FIELD: &str = "job sync artifact ref";

fn visit_install_order(
    source_registry: &super::FilePath,
    artifact_ref: &str,
    visited: &mut super::OrderedSet<String>,
    order: &mut impl crate::bounded::VecSink<String>,
) -> super::Result<()> {
    super::fields::validate_ref(artifact_ref, ARTIFACT_REF_FIELD)?;
    let mut pending = Vec::with_capacity(1);
    super::fields::push_bounded(
        &mut pending,
        (artifact_ref.to_string(), false),
        super::fields::MAX_JOB_REFS,
        INSTALL_FRAMES,
    )?;
    while let Some((current_ref, is_exit_frame)) = pending.pop() {
        super::fields::validate_ref(&current_ref, ARTIFACT_REF_FIELD)?;
        if is_exit_frame {
            super::fields::push_bounded(order, current_ref, super::fields::MAX_JOB_REFS, "job sync install order")?;
            continue;
        }
        if visited.insert(current_ref.clone()) {
            push_install_frames(source_registry, current_ref, &mut pending)?;
        }
    }
    Ok(())
}

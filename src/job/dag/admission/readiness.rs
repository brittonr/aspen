//! Target-side readiness of an admission request: the selected stages of the target graph, their
//! Trellis order and per-stage verdicts, and the target registry's dependency closure.

/// What a scan of the target registry found for an admission request.
pub(in super::super) struct TargetScan {
    pub(in super::super) has_target_closure: bool,
    pub(in super::super) has_valid_topology: bool,
    pub(in super::super) has_executable_artifacts: bool,
    pub(in super::super) closure_refs: Vec<String>,
    pub(in super::super) stage_order: Vec<String>,
    pub(in super::super) stage_verdicts: Vec<super::super::AdmissionStageVerdict>,
}

struct StageScanInput<'a> {
    node_id: &'a str,
    plan: &'a super::super::facade::topology::TrellisExecutionPlan,
    node_map: &'a super::super::OrderedMap<&'a str, &'a super::super::JobNode>,
    completed_indices: &'a [u64],
}

const STAGE_VERDICTS: &str = "job admission stage verdicts";

/// Scan the target graph named by `request`; an unreadable graph fails every readiness gate.
pub(in super::super) fn scan_target(
    target_registry: &super::super::FilePath,
    request: &super::super::JobAdmissionRequest,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> super::super::Result<TargetScan> {
    let mut scan = TargetScan {
        has_target_closure: true,
        has_valid_topology: true,
        has_executable_artifacts: true,
        closure_refs: Vec::new(),
        stage_order: Vec::new(),
        stage_verdicts: Vec::new(),
    };
    let dag = match super::super::read_job_dag(target_registry, &request.job_ref) {
        Ok(dag) => dag,
        Err(error) => {
            scan.has_target_closure = false;
            scan.has_valid_topology = false;
            scan.has_executable_artifacts = false;
            diagnostics.push_item(format!("target job not available: {error}"));
            return Ok(scan);
        }
    };
    let selected = selected_stage_set(&dag, &request.stage_ids, diagnostics, &mut scan.stage_verdicts)?;
    let has_unknown_stage = request.stage_ids.iter().any(|stage_id| !dag.nodes.iter().any(|node| node.id == *stage_id));
    if has_unknown_stage {
        scan.has_valid_topology = false;
    }
    scan_topology(&dag, &selected, diagnostics, &mut scan)?;
    let (is_complete, refs, notes) = target_closure_state(target_registry, &dag, &selected)?;
    scan.has_target_closure = is_complete;
    scan.closure_refs = refs;
    diagnostics.extend_cloned_items(&notes);
    debug_assert!(!request.job_ref.is_empty());
    debug_assert_eq!(scan.has_target_closure, notes.is_empty());
    Ok(scan)
}

fn scan_topology(
    dag: &super::super::JobDag,
    selected: &super::super::OrderedSet<String>,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    scan: &mut TargetScan,
) -> super::super::Result<()> {
    let plan = match super::super::facade::topology::trellis_execution_plan(&dag.nodes, &dag.edges) {
        Ok(plan) => plan,
        Err(error) => {
            scan.has_valid_topology = false;
            diagnostics.push_item(format!("trellis topology denied: {error}"));
            return Ok(());
        }
    };
    let node_map = dag.nodes.iter().map(|node| (node.id.as_str(), node)).collect::<super::super::OrderedMap<_, _>>();
    let mut completed_indices = Vec::new();
    for node_id in plan.kernel.order_ids.iter().filter(|node_id| selected.contains(*node_id)) {
        let input = StageScanInput {
            node_id,
            plan: &plan,
            node_map: &node_map,
            completed_indices: &completed_indices,
        };
        let node_index = scan_stage(input, diagnostics, scan)?;
        super::super::bridge::fields::push_bounded(
            &mut completed_indices,
            node_index,
            super::super::bridge::fields::MAX_JOB_NODES,
            "job admission completed node indices",
        )?;
    }
    debug_assert_eq!(completed_indices.len(), scan.stage_order.len());
    debug_assert!(completed_indices.len() <= super::super::bridge::fields::MAX_JOB_NODES);
    Ok(())
}

/// Record the verdict and order of one selected stage; returns its Trellis index.
fn scan_stage(
    input: StageScanInput<'_>,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    scan: &mut TargetScan,
) -> super::super::Result<u64> {
    let mut stage_diagnostics = Vec::new();
    if !super::super::facade::topology::dependencies_ready(input.plan, input.node_id, input.completed_indices) {
        scan.has_valid_topology = false;
        stage_diagnostics.push(format!("unsatisfied selected-stage dependencies for {}", input.node_id));
    }
    let node = input.node_map.get(input.node_id).ok_or_else(|| {
        super::super::Failure::invalid_harness(format!("job admission missing node {}", input.node_id))
    })?;
    if node.stage_artifact_ref.is_none() {
        scan.has_executable_artifacts = false;
        stage_diagnostics.push(format!("stage {} lacks artifact-backed executable operation", input.node_id));
    }
    diagnostics.extend_cloned_items(&stage_diagnostics);
    let verdict = super::super::AdmissionStageVerdict {
        stage_id: input.node_id.to_string(),
        decision: if stage_diagnostics.is_empty() { "pass" } else { "deny" }.to_string(),
        diagnostics: stage_diagnostics,
    };
    super::super::bridge::fields::push_bounded(
        &mut scan.stage_verdicts,
        verdict,
        super::super::bridge::fields::MAX_JOB_NODES,
        STAGE_VERDICTS,
    )?;
    let node_index = *input.plan.node_index.get(input.node_id).ok_or_else(|| {
        super::super::Failure::invalid_harness(format!("job admission missing trellis index for {}", input.node_id))
    })?;
    super::super::bridge::fields::push_bounded(
        &mut scan.stage_order,
        input.node_id.to_string(),
        super::super::bridge::fields::MAX_JOB_NODES,
        "job admission stage order",
    )?;
    debug_assert!(!input.node_id.is_empty());
    debug_assert!(scan.stage_order.len() <= super::super::bridge::fields::MAX_JOB_NODES);
    super::super::bridge::fields::usize_to_u64(node_index, "job admission completed node index")
}

/// The requested stages that are nodes of `dag` (every node when none is requested); each unknown
/// stage is denied with a diagnostic and a stage verdict.
fn selected_stage_set(
    dag: &super::super::JobDag,
    requested: &[String],
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    stage_verdicts: &mut impl crate::bounded::VecSink<super::super::AdmissionStageVerdict>,
) -> super::super::Result<super::super::OrderedSet<String>> {
    let known = dag.nodes.iter().map(|node| node.id.clone()).collect::<super::super::OrderedSet<_>>();
    if requested.is_empty() {
        return Ok(known);
    }
    let mut selected = super::super::OrderedSet::new();
    for stage_id in requested {
        if known.contains(stage_id) {
            selected.insert(stage_id.clone());
            continue;
        }
        record_unknown_stage(stage_id, diagnostics, stage_verdicts)?;
    }
    Ok(selected)
}

fn record_unknown_stage(
    stage_id: &str,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    stage_verdicts: &mut impl crate::bounded::VecSink<super::super::AdmissionStageVerdict>,
) -> super::super::Result<()> {
    let diagnostic = format!("unknown selected stage {stage_id}");
    debug_assert!(!diagnostic.is_empty());
    debug_assert!(diagnostic.contains(stage_id));
    super::super::bridge::fields::push_bounded(
        diagnostics,
        diagnostic.clone(),
        super::super::bridge::fields::MAX_JOB_REFS,
        "job admission diagnostics",
    )?;
    let verdict = super::super::AdmissionStageVerdict {
        stage_id: stage_id.to_string(),
        decision: "deny".to_string(),
        diagnostics: vec![diagnostic],
    };
    super::super::bridge::fields::push_bounded(
        stage_verdicts,
        verdict,
        super::super::bridge::fields::MAX_JOB_NODES,
        STAGE_VERDICTS,
    )
}

/// `job_artifact_ref` and the stage artifacts of the selected nodes, sorted and distinct.
fn selected_roots(
    job_artifact_ref: String,
    dag: &super::super::JobDag,
    selected: &super::super::OrderedSet<String>,
) -> super::super::Result<Vec<String>> {
    let mut roots = vec![job_artifact_ref];
    for node in dag.nodes.iter().filter(|node| selected.contains(&node.id)) {
        if let Some(stage_artifact_ref) = node.stage_artifact_ref.as_ref() {
            super::super::bridge::fields::push_bounded(
                &mut roots,
                stage_artifact_ref.clone(),
                super::super::bridge::fields::MAX_JOB_REFS,
                "job admission roots",
            )?;
        }
    }
    roots.sort();
    roots.dedup();
    Ok(roots)
}

/// The closure roots of the selected stages in the target registry at `target_registry`.
pub(in super::super) fn admission_roots(
    target_registry: &super::super::FilePath,
    dag: &super::super::JobDag,
    selected: &super::super::OrderedSet<String>,
) -> super::super::Result<Vec<String>> {
    selected_roots(super::super::job_artifact_ref(target_registry, &dag.job_ref)?, dag, selected)
}

/// The closure roots of the selected stages in the capability-scoped target registry.
pub(in super::super) fn admission_roots_with_root(
    target_registry: &crate::objects::CapabilityArtifactRoot,
    dag: &super::super::JobDag,
    selected: &super::super::OrderedSet<String>,
) -> super::super::Result<Vec<String>> {
    selected_roots(super::super::job_artifact_ref_with_root(target_registry, &dag.job_ref)?, dag, selected)
}

/// Whether the target holds the selected stages' full closure, the closure refs, and the notes on
/// every missing or mismatched artifact.
fn target_closure_state(
    target_registry: &super::super::FilePath,
    dag: &super::super::JobDag,
    selected: &super::super::OrderedSet<String>,
) -> super::super::Result<(bool, Vec<String>, Vec<String>)> {
    let roots = match admission_roots(target_registry, dag, selected) {
        Ok(roots) => roots,
        Err(error) => return Ok((false, Vec::new(), vec![format!("target closure roots denied: {error}")])),
    };
    let closure = match crate::objects::dependency_closure(target_registry, &roots) {
        Ok(closure) => closure,
        Err(error) => return Ok((false, Vec::new(), vec![format!("target closure computation failed: {error}")])),
    };
    let closure_refs = closure.closure_refs;
    let diagnostic_slots = closure.missing_refs.len().saturating_add(closure_refs.len());
    let mut diagnostics = Vec::with_capacity(diagnostic_slots);
    diagnostics.extend(closure.missing_refs.iter().map(|missing| format!("target closure missing {missing}")));
    diagnostics.extend(
        closure_refs
            .iter()
            .filter_map(|artifact_ref| target_closure_artifact_diagnostic(target_registry, artifact_ref)),
    );
    debug_assert!(!roots.is_empty());
    debug_assert!(diagnostics.len() <= diagnostic_slots);
    Ok((diagnostics.is_empty(), closure_refs, diagnostics))
}

fn target_closure_artifact_diagnostic(target_registry: &super::super::FilePath, artifact_ref: &str) -> Option<String> {
    match crate::objects::read_artifact(target_registry, artifact_ref) {
        Ok(artifact) if artifact.artifact_ref == artifact_ref => None,
        Ok(artifact) => Some(format!("target artifact key {artifact_ref} contains envelope {}", artifact.artifact_ref)),
        Err(error) => Some(format!("target artifact {artifact_ref} unreadable: {error}")),
    }
}

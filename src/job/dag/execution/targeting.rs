//! The target-side selection checks of a loopback execution: the selected stages are the admitted
//! Trellis order of the whole target graph, the recomputed target closure is the admitted closure,
//! and the admission binds every policy, capability, and resource ref of the request.

/// The target registry (a path or a capability-scoped root), request, admission, and graph a
/// target selection is checked against.
pub(in super::super) struct SelectionInput<'a, R: ?Sized> {
    pub(in super::super) target_registry: &'a R,
    pub(in super::super) request: &'a super::super::JobExecutionRequest,
    pub(in super::super) admission: &'a super::super::JobAdmissionReceipt,
    pub(in super::super) dag: &'a super::super::JobDag,
}

/// Record check `name` as passed when `is_ok`; otherwise as failed, with `diagnostic`.
fn record_check(
    checks: &mut impl crate::bounded::VecSink<(&'static str, &'static str)>,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    (name, is_ok): (&'static str, bool),
    diagnostic: impl FnOnce() -> String,
) {
    super::super::bridge::fields::push_check(checks, name, is_ok);
    if !is_ok {
        diagnostics.push_item(diagnostic());
    }
}

/// Whether every ref in `refs` is among the admission's bound refs.
pub(in super::super) fn refs_are_bound_in_admission(refs: &[String], admission_refs: &[String]) -> bool {
    refs.iter().all(|reference| admission_refs.iter().any(|admission_ref| admission_ref == reference))
}

fn has_request_ref_bindings(
    request: &super::super::JobExecutionRequest,
    admission: &super::super::JobAdmissionReceipt,
) -> bool {
    [&request.policy_refs, &request.capability_refs, &request.resource_refs]
        .into_iter()
        .all(|refs| refs_are_bound_in_admission(refs, &admission.refs))
}

/// The shared selection checks; `recompute` derives the target closure of a stage order.
fn check_selection<R: ?Sized>(
    input: SelectionInput<'_, R>,
    recompute: impl FnOnce(&R, &super::super::JobDag, &[String]) -> super::super::Result<Vec<String>>,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    checks: &mut impl crate::bounded::VecSink<(&'static str, &'static str)>,
) -> super::super::Result<()> {
    let SelectionInput {
        target_registry,
        request,
        admission,
        dag,
    } = input;
    let stage_order = if request.stage_ids.is_empty() {
        admission.stage_order.clone()
    } else {
        request.stage_ids.clone()
    };
    record_check(checks, diagnostics, ("selected-stage-binding", stage_order == admission.stage_order), || {
        "job execution selected stages do not match admission stage order".to_string()
    });
    let full_stage_order =
        super::super::facade::topology::trellis_execution_plan(&dag.nodes, &dag.edges)?.kernel.order_ids;
    record_check(checks, diagnostics, ("selected-stages-full-target", stage_order == full_stage_order), || {
        "job execution loopback currently requires admitted stages to cover the full target DAG".to_string()
    });
    match recompute(target_registry, dag, &stage_order) {
        Ok(closure_refs) => {
            let has_recomputed_closure = super::super::bridge::fields::sorted_unique(&closure_refs)
                == super::super::bridge::fields::sorted_unique(&admission.closure_refs);
            record_check(checks, diagnostics, ("target-closure-recomputed", has_recomputed_closure), || {
                "job execution recomputed target closure diverges from admission closure".to_string()
            });
        }
        Err(error) => {
            super::super::bridge::fields::push_check(checks, "target-closure-recomputed", false);
            diagnostics.push_item(format!("job execution target closure recompute failed: {error}"));
        }
    }
    record_check(checks, diagnostics, ("request-ref-binding", has_request_ref_bindings(request, admission)), || {
        "job execution request policy/capability/resource refs are not all bound by admission".to_string()
    });
    debug_assert!(checks.item_count() >= 4);
    debug_assert!(!full_stage_order.is_empty());
    Ok(())
}

pub(in super::super) fn check_target_selection(
    input: SelectionInput<'_, super::super::FilePath>,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    checks: &mut impl crate::bounded::VecSink<(&'static str, &'static str)>,
) -> super::super::Result<()> {
    check_selection(input, recompute_execution_closure, diagnostics, checks)
}

pub(in super::super) fn check_target_selection_with_root(
    input: SelectionInput<'_, crate::objects::CapabilityArtifactRoot>,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    checks: &mut impl crate::bounded::VecSink<(&'static str, &'static str)>,
) -> super::super::Result<()> {
    check_selection(input, recompute_execution_closure_with_root, diagnostics, checks)
}

/// The closure refs of a target closure that lacks no ref.
fn complete_closure_refs(closure: crate::objects::ArtifactClosure) -> super::super::Result<Vec<String>> {
    if !closure.missing_refs.is_empty() {
        return Err(super::super::Failure::invalid_harness(format!(
            "job execution target closure missing refs: {}",
            closure.missing_refs.join(",")
        )));
    }
    Ok(closure.closure_refs)
}

fn recompute_execution_closure(
    target_registry: &super::super::FilePath,
    dag: &super::super::JobDag,
    stage_order: &[String],
) -> super::super::Result<Vec<String>> {
    let selected = stage_order.iter().cloned().collect::<super::super::OrderedSet<_>>();
    let roots = super::super::gating::readiness::admission_roots(target_registry, dag, &selected)?;
    complete_closure_refs(crate::objects::dependency_closure(target_registry, &roots)?)
}

fn recompute_execution_closure_with_root(
    target_registry: &crate::objects::CapabilityArtifactRoot,
    dag: &super::super::JobDag,
    stage_order: &[String],
) -> super::super::Result<Vec<String>> {
    let selected = stage_order.iter().cloned().collect::<super::super::OrderedSet<_>>();
    let roots = super::super::gating::readiness::admission_roots_with_root(target_registry, dag, &selected)?;
    complete_closure_refs(crate::objects::dependency_closure_with_root(target_registry, &roots)?)
}

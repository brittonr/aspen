//! One-line operator summaries of retention artifacts.

use molten_preserves_core::model::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

mod ledger;

/// The renderers [`summary`] tries, in the order the shell tried its parsers.
const RENDERERS: [fn(&PackedValue) -> Option<String>; 9] = [
    base_text,
    admission_text,
    peer_text,
    live_text,
    gate_text,
    audit_text,
    ledger::explain_text,
    ledger::profile_text,
    ledger::stored_text,
];

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// The summary line of the first artifact kind `value` parses as.
pub fn summary(value: &PackedValue) -> crate::failure::Result<String> {
    RENDERERS
        .iter()
        .find_map(|render| render(value))
        .ok_or_else(|| crate::failure::KernelError::invalid_harness("unsupported retention artifact"))
}

fn base_text(value: &PackedValue) -> Option<String> {
    if let Ok(profile) = crate::holds::standing::parse_class_profile(value) {
        return Some(format!(
            "retention class ref={} class={} min={} max={} policies={} diagnostics={}",
            profile.profile_ref,
            profile.class_name,
            profile.minimum_age_seconds,
            profile.maximum_age_seconds.map_or_else(|| "none".to_string(), |value| value.to_string()),
            profile.policy_refs.len(),
            profile.diagnostics.join(",")
        ));
    }
    if let Ok(pin) = crate::holds::anchor::parse_pin(value) {
        return Some(format!(
            "retention pin ref={} object={} kind={} class={} source={} owner={}",
            pin.pin_ref, pin.object_ref, pin.object_kind, pin.retention_class, pin.source, pin.owner_ref
        ));
    }
    let index = crate::holds::reach::parse_reference_index(value).ok()?;
    debug_assert!(!index.index_ref.is_empty());
    debug_assert!(!index.object_ref.is_empty());
    Some(format!(
        "retention index ref={} object={} kind={} pins={} retained={} remote={} complete={}",
        index.index_ref,
        index.object_ref,
        index.object_kind,
        index.pin_refs.len(),
        index.retained_refs.len(),
        index.remote_refs.len(),
        index.is_complete
    ))
}

fn admission_text(value: &PackedValue) -> Option<String> {
    let admission = crate::screen::consent::parse_evidence_admission(value).ok()?;
    Some(format!(
        "retention admission ref={} kind={} decision={} object={} class={} action={} current={} revoked={} diagnostics={}",
        admission.admission_ref,
        admission.kind,
        admission.decision,
        admission.object_ref,
        admission.retention_class,
        admission.action,
        admission.is_current,
        admission.revoked_refs.len(),
        admission.diagnostics.join(",")
    ))
}

fn peer_text(value: &PackedValue) -> Option<String> {
    if let Ok(request) = crate::peer::ask::parse_remote_gc_clearance_request(value) {
        return Some(format!(
            "retention remote clearance request ref={} requester={} peer={} remote={} object={} class={} action={} evidence={}",
            request.request_ref,
            request.requester_ref,
            request.peer_ref,
            request.remote_ref,
            request.object_ref,
            request.retention_class,
            request.action,
            request.evidence_refs.len()
        ));
    }
    if let Ok(response) = crate::peer::answer::parse_remote_gc_clearance_response(value) {
        return Some(format!(
            "retention remote clearance response ref={} decision={} request={} clearance={} peer={} remote={} diagnostics={}",
            response.response_ref,
            response.decision,
            response.request_ref,
            response.clearance_ref,
            response.request.peer_ref,
            response.request.remote_ref,
            response.diagnostics.join(",")
        ));
    }
    let import = crate::peer::intake::parse_remote_gc_clearance_import(value).ok()?;
    debug_assert!(!import.import_ref.is_empty());
    debug_assert!(!import.request_ref.is_empty());
    Some(format!(
        "retention remote clearance import ref={} decision={} request={} response={} clearance={} peer={} remote={} diagnostics={}",
        import.import_ref,
        import.decision,
        import.request_ref,
        import.response_ref,
        import.clearance_ref.as_deref().unwrap_or("none"),
        import.peer_ref,
        import.remote_ref,
        import.diagnostics.join(",")
    ))
}

fn live_text(value: &PackedValue) -> Option<String> {
    if let Ok(workflow) = crate::peer::relay::parse_remote_gc_clearance_live_workflow(value) {
        return Some(format!(
            "retention remote clearance live workflow ref={} decision={} request={} response={} import={} clearance={} peer={} remote={} diagnostics={}",
            workflow.workflow_ref,
            workflow.decision,
            workflow.request_ref,
            workflow.response_ref,
            workflow.import_ref,
            workflow.clearance_ref.as_deref().unwrap_or("none"),
            workflow.peer_ref,
            workflow.remote_ref,
            workflow.diagnostics.join(",")
        ));
    }
    let clearance = crate::peer::slip::parse_remote_gc_clearance(value).ok()?;
    debug_assert!(!clearance.clearance_ref.is_empty());
    debug_assert!(!clearance.object_ref.is_empty());
    Some(format!(
        "retention remote clearance ref={} decision={} peer={} remote={} object={} class={} action={} current={} retained={} revoked={} diagnostics={}",
        clearance.clearance_ref,
        clearance.decision,
        clearance.peer_ref,
        clearance.remote_ref,
        clearance.object_ref,
        clearance.retention_class,
        clearance.action,
        clearance.is_current,
        clearance.retained_refs.len(),
        clearance.revoked_refs.len(),
        clearance.diagnostics.join(",")
    ))
}

fn gate_text(value: &PackedValue) -> Option<String> {
    if let Ok(plan) = crate::sweep::draft::parse_gc_plan(value) {
        return Some(format!(
            "retention gc plan ref={} decision={} subsystem={} action={} object={} class={} requester={} index={} gates={} diagnostics={}",
            plan.plan_ref,
            plan.decision,
            plan.subsystem,
            plan.action,
            plan.object_ref,
            plan.retention_class,
            plan.requester_ref.as_deref().unwrap_or("none"),
            plan.index_ref,
            plan.gates.len(),
            plan.diagnostics.join(",")
        ));
    }
    let apply = crate::sweep::commit::parse_gc_apply(value).ok()?;
    debug_assert!(!apply.apply_ref.is_empty());
    debug_assert!(!apply.plan_ref.is_empty());
    Some(format!(
        "retention gc apply ref={} decision={} subsystem={} action={} object={} class={} plan={} recomputed={} receipt={} tombstone={} diagnostics={}",
        apply.apply_ref,
        apply.decision,
        apply.subsystem,
        apply.action,
        apply.object_ref,
        apply.retention_class,
        apply.plan_ref,
        apply.recomputed_plan_ref,
        apply.retention_receipt_ref.as_deref().unwrap_or("none"),
        apply.tombstone_ref.as_deref().unwrap_or("none"),
        apply.diagnostics.join(",")
    ))
}

fn audit_text(value: &PackedValue) -> Option<String> {
    if let Ok(execute) = crate::sweep::launch::parse_gc_execution_gate(value) {
        return Some(format!(
            "retention gc execute ref={} decision={} subsystem={} action={} object={} class={} apply={} plan={} receipt={} tombstone={} diagnostics={}",
            execute.execution_ref,
            execute.decision,
            execute.subsystem,
            execute.action,
            execute.object_ref,
            execute.retention_class,
            execute.apply_ref.as_deref().unwrap_or("none"),
            execute.plan_ref.as_deref().unwrap_or("none"),
            execute.retention_receipt_ref.as_deref().unwrap_or("none"),
            execute.tombstone_ref.as_deref().unwrap_or("none"),
            execute.diagnostics.join(",")
        ));
    }
    let audit = crate::sweep::trail::parse_gc_audit(value).ok()?;
    debug_assert!(!audit.audit_ref.is_empty());
    debug_assert!(!audit.execution_ref.is_empty());
    Some(format!(
        "retention gc audit ref={} decision={} subsystem={} action={} object={} class={} plan={} apply={} execution={} receipt={} tombstone={} diagnostics={}",
        audit.audit_ref,
        audit.decision,
        audit.subsystem,
        audit.action,
        audit.object_ref,
        audit.retention_class,
        audit.plan_ref.as_deref().unwrap_or("none"),
        audit.apply_ref.as_deref().unwrap_or("none"),
        audit.execution_ref,
        audit.retention_receipt_ref.as_deref().unwrap_or("none"),
        audit.tombstone_ref.as_deref().unwrap_or("none"),
        audit.diagnostics.join(",")
    ))
}

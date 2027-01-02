//! Plan admission: required refs, distinct task ids, an explicit compatibility window, a transcript
//! rerun before any cutover, and no claim to replace external workflows.

use alloc::collections::*;

use crate::failure::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Claims an upgrade session must never make.
const FORBIDDEN_CLAIMS: &[&str] = &[
    "compatible with ucm",
    "ucm compatible",
    "ucm-compatible",
    "replace git",
    "replaces git",
    "replace cargo",
    "replaces cargo",
    "replace nix",
    "replaces nix",
    "replace cairn",
    "replaces cairn",
    "replace human review",
    "replaces human review",
];

/// The plan fields both plan forms admit alike.
struct PlanBody<'a> {
    reason: &'a str,
    summary: &'a str,
    initiator_ref: &'a str,
    capability_refs: &'a [String],
    affected_refs: &'a [String],
    impact_refs: &'a [String],
    rollback_refs: &'a [String],
    policy_refs: &'a [String],
    evidence_refs: &'a [String],
    compatibility: &'a UpgradeCompatibilityWindow,
}

pub(crate) fn validate_plan_input<G>(input: &UpgradePlanInput<G>) -> Result<()> {
    codec::require_non_empty(&input.session_id, codec::FieldLabel("upgrade session id"))?;
    codec::require_non_empty(&input.reason, codec::FieldLabel("upgrade reason"))?;
    codec::require_non_empty(&input.summary, codec::FieldLabel("upgrade summary"))?;
    validate_body(&PlanBody {
        reason: &input.reason,
        summary: &input.summary,
        initiator_ref: &input.initiator_ref,
        capability_refs: &input.capability_refs,
        affected_refs: &input.affected_refs,
        impact_refs: &input.impact_refs,
        rollback_refs: &input.rollback_refs,
        policy_refs: &input.policy_refs,
        evidence_refs: &input.evidence_refs,
        compatibility: &input.compatibility,
    })?;
    validate_tasks(input.tasks.iter().map(|task| (task.task_id.as_str(), validate_task_input(task))))
}

pub(crate) fn validate_parsed_plan<V>(plan: &UpgradePlan<V>) -> Result<()> {
    codec::require_non_empty(&plan.session_id, codec::FieldLabel("upgrade session id"))?;
    validate_body(&PlanBody {
        reason: &plan.reason,
        summary: &plan.summary,
        initiator_ref: &plan.initiator_ref,
        capability_refs: &plan.capability_refs,
        affected_refs: &plan.affected_refs,
        impact_refs: &plan.impact_refs,
        rollback_refs: &plan.rollback_refs,
        policy_refs: &plan.policy_refs,
        evidence_refs: &plan.evidence_refs,
        compatibility: &plan.compatibility,
    })?;
    validate_tasks(plan.tasks.iter().map(|task| (task.task_id.as_str(), validate_task(task))))?;
    let has_kind = |kind: &str| plan.tasks.iter().any(|task| task.kind == kind);
    if has_kind("cutover") && !has_kind("transcript-rerun") {
        return Err(KernelError::invalid_harness("upgrade cutover requires a transcript-rerun task before cutover"));
    }
    debug_assert!(!plan.session_id.is_empty());
    debug_assert!(!plan.tasks.is_empty());
    Ok(())
}

fn validate_body(body: &PlanBody<'_>) -> Result<()> {
    codec::validate_ref(body.initiator_ref, molten_preserves_core::view::FieldLabel("upgrade initiator ref"))?;
    codec::require_non_empty_refs(body.capability_refs, "upgrade capability refs")?;
    codec::require_non_empty_refs(body.affected_refs, "upgrade affected refs")?;
    codec::require_non_empty_refs(body.impact_refs, "upgrade impact refs")?;
    codec::REFS.validate_refs(body.rollback_refs, "upgrade rollback ref")?;
    codec::require_non_empty_refs(body.policy_refs, "upgrade policy refs")?;
    codec::require_non_empty_refs(body.evidence_refs, "upgrade evidence refs")?;
    validate_external_workflow_non_claims(WorkflowClaimText {
        reason: body.reason,
        summary: body.summary,
    })?;
    validate_compatibility(body.compatibility)
}

/// At least one task, each admitted (its result given in plan order) under a distinct id.
fn validate_tasks<'a>(tasks: impl Iterator<Item = (&'a str, Result<()>)>) -> Result<()> {
    let mut seen = BTreeSet::new();
    let mut has_task = false;
    for (task_id, admission) in tasks {
        has_task = true;
        admission?;
        if !seen.insert(task_id) {
            return Err(KernelError::invalid_harness(format!("duplicate upgrade task id {task_id}")));
        }
    }
    if has_task {
        Ok(())
    } else {
        Err(KernelError::invalid_harness("upgrade plan must contain at least one task"))
    }
}

struct WorkflowClaimText<'a> {
    reason: &'a str,
    summary: &'a str,
}

fn validate_external_workflow_non_claims(text: WorkflowClaimText<'_>) -> Result<()> {
    let claim = format!("{}\n{}", text.reason, text.summary).to_ascii_lowercase();
    match FORBIDDEN_CLAIMS.iter().find(|forbidden| claim.contains(**forbidden)) {
        Some(forbidden) => Err(KernelError::invalid_harness(format!(
            "upgrade sessions are coordination evidence only and do not replace external workflows or claim UCM compatibility: {forbidden}"
        ))),
        None => Ok(()),
    }
}

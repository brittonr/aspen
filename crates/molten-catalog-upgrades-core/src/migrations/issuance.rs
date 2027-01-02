//! The receipt each upgrade operation issues: session creation, name pointer moves, task
//! completion and cutover, rollback, and cleanup admission.

use molten_preserves_core::model::*;

use crate::failure::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// A session admits only a plan with policy and capability refs.
pub fn admit_session<V>(plan: &UpgradePlan<V>) -> Result<()> {
    if plan.policy_refs.is_empty() {
        return Err(KernelError::invalid_harness("upgrade session missing policy refs"));
    }
    if plan.capability_refs.is_empty() {
        return Err(KernelError::invalid_harness("upgrade session missing capability refs"));
    }
    Ok(())
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn session_receipt_value<V>(plan: &UpgradePlan<V>) -> Result<PackedValue> {
    upgrade_receipt_value(&UpgradeReceiptValueInput {
        operation: "session-create",
        decision: "pass",
        session_id: &plan.session_id,
        plan_ref: &plan.plan_ref,
        task_id: None,
        refs: &plan.bound_refs(),
        diagnostics: &[],
        checks: &[
            ("plan-shape", "pass"),
            ("policy-admission", "pass"),
            ("capability-admission", "pass"),
            ("impact-set-bound", "pass"),
            ("compatibility-window", "pass"),
            ("no-ucm-clone", "pass"),
        ],
    })
}

/// Target `(name, artifact_ref)` validated by [`validate_name_pointer_target`].
#[derive(Clone, Copy, Debug)]
pub struct NamePointerTarget<'a> {
    pub name: &'a str,
    pub artifact_ref: &'a str,
}

/// Admits a name pointer move before the shell reads the current pointer.
pub fn validate_name_pointer_target(target: NamePointerTarget<'_>) -> Result<()> {
    codec::require_non_empty(target.name, codec::FieldLabel("name pointer name"))?;
    codec::validate_ref(target.artifact_ref, codec::FieldLabel("name pointer artifact ref"))
}

pub fn name_pointer_receipt_value(artifact_ref: &str) -> Result<PackedValue> {
    upgrade_receipt_value(&UpgradeReceiptValueInput {
        operation: "name-pointer-set",
        decision: "pass",
        session_id: "local-name-pointer",
        plan_ref: artifact_ref,
        task_id: None,
        refs: &[artifact_ref.to_string()],
        diagnostics: &[],
        checks: &[("names-are-metadata", "pass"), ("immutable-artifact-unchanged", "pass")],
    })
}

/// The receipt of one task execution; a cutover task's operation is `cutover`.
pub fn task_receipt_value<V>(
    plan: &UpgradePlan<V>,
    task: &UpgradeTask,
    outcome: &TaskOutcome,
    refs: &[String],
) -> Result<PackedValue> {
    task_operation_receipt(
        plan,
        task,
        outcome,
        refs,
        if task.kind == "cutover" {
            "cutover"
        } else {
            "task-complete"
        },
    )
}

pub fn rollback_receipt_value<V>(
    plan: &UpgradePlan<V>,
    task: &UpgradeTask,
    outcome: &TaskOutcome,
) -> Result<PackedValue> {
    task_operation_receipt(plan, task, outcome, &crate::migrations::chores::task_refs(task), "rollback")
}

fn task_operation_receipt<V>(
    plan: &UpgradePlan<V>,
    task: &UpgradeTask,
    outcome: &TaskOutcome,
    refs: &[String],
    operation: &str,
) -> Result<PackedValue> {
    upgrade_receipt_value(&UpgradeReceiptValueInput {
        operation,
        decision: outcome.decision,
        session_id: &plan.session_id,
        plan_ref: &plan.plan_ref,
        task_id: Some(&task.task_id),
        refs,
        diagnostics: &outcome.diagnostics,
        checks: &outcome.checks,
    })
}

/// Admits a cleanup target before the shell scans for its holders.
pub fn validate_cleanup_target(artifact_ref: &str) -> Result<()> {
    codec::validate_ref(artifact_ref, molten_preserves_core::view::FieldLabel("cleanup artifact ref"))
}

/// Cleanup of `artifact_ref` passes only when nothing retains it (`diagnostics` names each holder).
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn cleanup_receipt_value(artifact_ref: &str, diagnostics: &[String]) -> Result<PackedValue> {
    let is_clear = diagnostics.is_empty();
    upgrade_receipt_value(&UpgradeReceiptValueInput {
        operation: "cleanup",
        decision: if is_clear { "pass" } else { "deny" },
        session_id: "cleanup",
        plan_ref: artifact_ref,
        task_id: None,
        refs: &[artifact_ref.to_string()],
        diagnostics,
        checks: &[
            ("reference-index-empty", pass_fail(is_clear)),
            ("cleanup-safety", pass_fail(is_clear)),
        ],
    })
}

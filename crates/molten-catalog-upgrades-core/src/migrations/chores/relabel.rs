//! The pure halves of the tasks the shell resolves against its store: alias and move pointer
//! values, the move's current-target check, and the cleanup evidence and admission outcomes.

use molten_preserves_core::model::*;

use crate::failure::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Parameters for [`pending_pointer_value`].
#[derive(Clone, Copy, Debug)]
pub struct PendingPointerSpec<'a> {
    pub plan_ref: &'a str,
    pub pointer_kind: &'a str,
    pub artifact_ref: &'a str,
    pub previous_ref: Option<&'a str>,
}

/// The pointer a task publishes before its receipt exists: its receipt ref is the task's pending
/// receipt ref.
pub fn pending_pointer_value(task: &UpgradeTask, spec: PendingPointerSpec<'_>) -> Result<PackedValue> {
    let pending_receipt_ref = local_ref(LocalRefSpec {
        kind: "upgrade-pending-receipt",
        plan_ref: spec.plan_ref,
        task_id: &task.task_id,
    });
    name_pointer_value(&NamePointerInput {
        name: &task.subject,
        pointer_kind: spec.pointer_kind,
        artifact_ref: spec.artifact_ref,
        previous_ref: spec.previous_ref,
        receipt_ref: &pending_receipt_ref,
    })
}

/// The ref a compatibility alias points at.
pub fn alias_target(task: &UpgradeTask) -> Result<&str> {
    task.to_ref
        .as_deref()
        .ok_or_else(|| KernelError::invalid_harness("compatibility alias missing target ref"))
}

/// The outcome once the alias pointer is published: old and new names coexist.
pub fn alias_published() -> TaskOutcome {
    TaskOutcome::pass(vec![("compatibility-alias", "pass"), ("old-and-new-coexist", "pass")])
}

/// The outcome once the moved pointer is published: only metadata moved.
pub fn move_published() -> TaskOutcome {
    TaskOutcome::pass(vec![
        ("metadata-pointer-move", "pass"),
        ("artifact-content-immutable", "pass"),
    ])
}

/// The from and to refs a name move needs.
pub fn move_refs(task: &UpgradeTask) -> Result<(&str, &str)> {
    let from_ref =
        task.from_ref.as_deref().ok_or_else(|| KernelError::invalid_harness("move-name missing from ref"))?;
    let to_ref = task.to_ref.as_deref().ok_or_else(|| KernelError::invalid_harness("move-name missing to ref"))?;
    Ok((from_ref, to_ref))
}

/// The denial when the name currently points elsewhere than the move's from ref.
pub fn move_conflict(task: &UpgradeTask, current_ref: Option<&str>, from_ref: &str) -> Option<TaskOutcome> {
    let current_ref = current_ref.filter(|current_ref| *current_ref != from_ref)?;
    Some(TaskOutcome::deny(
        vec![format!(
            "name {} currently points to {current_ref}, expected {from_ref}",
            task.subject
        )],
        vec![("current-pointer", "fail")],
    ))
}

/// The artifact a cleanup task asks to collect: its to, else from ref, else its subject.
pub fn cleanup_target(task: &UpgradeTask) -> &str {
    task.to_ref.as_deref().or(task.from_ref.as_deref()).unwrap_or(&task.subject)
}

/// The denial of a cleanup task missing retention or dependency impact evidence.
pub fn cleanup_evidence_denial(task: &UpgradeTask) -> Option<TaskOutcome> {
    let has_retention_evidence = !task.precondition_refs.is_empty();
    let has_dependency_impact_evidence = !task.postcondition_refs.is_empty();
    if has_retention_evidence && has_dependency_impact_evidence {
        return None;
    }
    let diagnostic = "cleanup requires retention and dependency impact evidence before destructive side effects";
    Some(TaskOutcome::deny(vec![diagnostic.to_string()], vec![
        ("retention-evidence-bound", pass_fail(has_retention_evidence)),
        ("dependency-impact-evidence-bound", pass_fail(has_dependency_impact_evidence)),
        ("cleanup-safety", "fail"),
    ]))
}

/// Whether cleanup admission authorized the destructive cleanup task.
#[octet::sealed_enum]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanupAdmission {
    Admitted,
    Denied,
}

/// The cleanup task outcome once cleanup admission decided with the receipt `receipt_ref`.
pub fn cleanup_outcome(admission: CleanupAdmission, receipt_ref: &str) -> TaskOutcome {
    let is_admitted = matches!(admission, CleanupAdmission::Admitted);
    let checks = vec![
        ("retention-evidence-bound", "pass"),
        ("dependency-impact-evidence-bound", "pass"),
        ("cleanup-safety", pass_fail(is_admitted)),
    ];
    if is_admitted {
        TaskOutcome::pass(checks)
    } else {
        TaskOutcome::deny(vec![format!("cleanup denied by receipt {receipt_ref}")], checks)
    }
}

//! Task order and cutover readiness. Completion is receipt-backed task status the shell reads from
//! its store through [`TaskCompletion`].

use crate::failure::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Whether a plan task has a passing, matching completion receipt.
pub trait TaskCompletion {
    type Error: From<KernelError>;

    fn is_complete(&mut self, task_id: &str) -> Result<bool, Self::Error>;
}

/// The first task before `task_id`, in plan order, that has not completed.
pub fn first_incomplete_prior_task<V, P>(
    plan: &UpgradePlan<V>,
    task_id: &str,
    completion: &mut P,
) -> Result<Option<String>, P::Error>
where
    P: TaskCompletion,
{
    for task in plan.tasks.iter().take_while(|task| task.task_id != task_id) {
        if !completion.is_complete(&task.task_id)? {
            return Ok(Some(task.task_id.clone()));
        }
    }
    Ok(None)
}

fn prior_task_message(task: &UpgradeTask, prior_task_id: &str) -> String {
    format!("upgrade task {} cannot run before prior task {prior_task_id} completes", task.task_id)
}

/// The refusal of a non-cutover task whose prior task has not completed.
pub fn prior_task_denial(task: &UpgradeTask, prior_task_id: &str) -> KernelError {
    KernelError::invalid_harness(prior_task_message(task, prior_task_id))
}

/// The denied cutover outcome when a prior task has not completed.
pub fn prior_cutover_outcome(task: &UpgradeTask, prior_task_id: &str) -> TaskOutcome {
    TaskOutcome::deny(vec![prior_task_message(task, prior_task_id)], vec![
        ("task-order", "fail"),
        ("metadata-cutover", "fail"),
        ("transcript-gate-before-cutover", "fail"),
    ])
}

/// Whether every task of the given kinds completed; `None` when the plan has no such task.
fn kinds_completed<V, P>(plan: &UpgradePlan<V>, kinds: &[&str], completion: &mut P) -> Result<Option<bool>, P::Error>
where P: TaskCompletion {
    let mut tasks = plan.tasks.iter().filter(|task| kinds.contains(&task.kind.as_str())).peekable();
    if tasks.peek().is_none() {
        return Ok(None);
    }
    for task in tasks {
        if !completion.is_complete(&task.task_id)? {
            return Ok(Some(false));
        }
    }
    Ok(Some(true))
}

/// Cutover passes only with exact refs, impact, compatibility, policy, capability, source-gate and
/// rollback evidence, a completed transcript rerun, and completed migrations and session drains.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn evaluate_cutover_readiness<V, P>(
    plan: &UpgradePlan<V>,
    task: &UpgradeTask,
    completion: &mut P,
) -> Result<TaskOutcome, P::Error>
where
    P: TaskCompletion,
{
    let compatibility = &plan.compatibility;
    let has_replay = kinds_completed(plan, &["transcript-rerun"], completion)?.unwrap_or(false);
    let is_migration_complete =
        kinds_completed(plan, &["migrate-schema", "migrate-storage"], completion)?.unwrap_or(true);
    let is_protocol_complete = kinds_completed(plan, &["drain-sessions"], completion)?.unwrap_or(true);
    let conditions = [
        (
            "exact-cutover-refs-bound",
            task.from_ref.is_some() && task.to_ref.is_some(),
            "cutover requires exact from/to refs",
        ),
        ("impact-query-bound", !plan.impact_refs.is_empty(), "cutover requires dependency impact evidence"),
        (
            "compatibility-bound",
            !compatibility.old_refs.is_empty()
                && !compatibility.new_refs.is_empty()
                && !compatibility.policy_refs.is_empty(),
            "cutover requires compatibility evidence",
        ),
        ("policy-evidence-bound", !plan.policy_refs.is_empty(), "cutover requires policy evidence"),
        (
            "capability-evidence-bound",
            !plan.capability_refs.is_empty(),
            "cutover requires capability evidence",
        ),
        (
            "source-gate-bound",
            !plan.evidence_refs.is_empty(),
            "cutover requires source-gate, provenance, build, or review evidence",
        ),
        ("rollback-strategy-bound", !plan.rollback_refs.is_empty(), "cutover requires rollback strategy refs"),
        (
            "",
            plan.tasks.iter().any(|candidate| candidate.kind == "transcript-rerun"),
            "cutover requires transcript replay task",
        ),
        ("replay-receipt-bound", has_replay, "cutover requires passing replay receipt"),
        ("migration-receipt-bound", is_migration_complete, "cutover requires completed migration receipts"),
        (
            "protocol-session-drain-bound",
            is_protocol_complete,
            "cutover requires completed protocol session drain",
        ),
    ];
    debug_assert_eq!(conditions.len(), 11);
    debug_assert!(!plan.session_id.is_empty());
    Ok(readiness_outcome(&conditions)?)
}

/// The outcome over `(check, holds, diagnostic)` conditions; a condition with an empty check name
/// gates readiness and diagnoses without a check of its own.
fn readiness_outcome(conditions: &[(&'static str, bool, &str)]) -> crate::failure::Result<TaskOutcome> {
    let is_ready = conditions.iter().all(|(_, holds, _)| *holds);
    let failed_count = conditions.iter().filter(|(_, holds, _)| !holds).count();
    molten_preserves_core::bounded::ensure_count_at_most(
        failed_count,
        MAX_UPGRADE_DIAGNOSTICS,
        "upgrade cutover diagnostics",
    )?;
    let diagnostics: Vec<String> = conditions
        .iter()
        .filter(|(_, holds, _)| !holds)
        .map(|(_, _, diagnostic)| (*diagnostic).to_string())
        .collect();
    let mut checks: Vec<_> = conditions
        .iter()
        .filter(|(name, _, _)| !name.is_empty())
        .map(|(name, holds, _)| (*name, pass_fail(*holds)))
        .collect();
    checks.push(("metadata-cutover", pass_fail(is_ready)));
    debug_assert_eq!(diagnostics.len(), failed_count);
    debug_assert_eq!(is_ready, diagnostics.is_empty());
    Ok(TaskOutcome {
        decision: if is_ready { "pass" } else { "deny" },
        diagnostics,
        checks,
    })
}

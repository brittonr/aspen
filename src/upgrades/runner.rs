//! Task execution: task order, the store and ledger reads each task kind needs, the pointer
//! publications it makes, and the receipt every execution leaves.

use molten_catalog_upgrades_core::migrations::TaskCompletion;

use super::*;

type Failure = crate::failures::Failure;
type Path = std::path::Path;
type ProtocolDrainGateEvidence = molten_catalog_upgrades_core::migrations::ProtocolDrainGateEvidence;
type Result<T, E = Failure> = std::result::Result<T, E>;
type TaskOutcome = molten_catalog_upgrades_core::migrations::TaskOutcome;
type TaskResolution = molten_catalog_upgrades_core::migrations::TaskResolution;
type UpgradeStore = crate::local_store::UpgradeStoreRoot;

const MAX_UPGRADE_DIAGNOSTICS: u64 = molten_catalog_upgrades_core::migrations::MAX_UPGRADE_DIAGNOSTICS;
const MAX_UPGRADE_REFS: u64 = molten_catalog_upgrades_core::migrations::MAX_UPGRADE_REFS;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradeTaskExecution {
    pub plan_ref: String,
    pub task_id: String,
    pub task_kind: String,
    pub receipt: UpgradeReceipt,
}

/// Task completion as the store's receipt-backed status records it.
struct StoredCompletion<'a> {
    root: &'a UpgradeStore,
    plan: &'a UpgradePlan,
}

impl TaskCompletion for StoredCompletion<'_> {
    type Error = Failure;

    fn is_complete(&mut self, task_id: &str) -> Result<bool> {
        Ok(shelf::read_status_receipt_ref(self.root, self.plan, task_id)?.is_some())
    }
}

pub fn execute_task(
    root: &UpgradeStore,
    ledger_root: &Path,
    task_key: PlanTaskKey<'_>,
) -> Result<UpgradeTaskExecution> {
    shelf::ensure_dirs(root)?;
    let plan = super::lifecycle::read_plan(root, task_key.plan_ref)?;
    let task = plan.task(task_key.task_id)?;
    debug_assert_eq!(task.task_id, task_key.task_id);
    let mut completion = StoredCompletion { root, plan: &plan };
    let prior = molten_catalog_upgrades_core::migrations::first_incomplete_prior_task(
        &plan,
        task_key.task_id,
        &mut completion,
    )?;
    if let Some(prior_task_id) = prior {
        if task.kind != "cutover" {
            return Err(molten_catalog_upgrades_core::migrations::prior_task_denial(task, &prior_task_id).into());
        }
        let before_state_ref = shelf::upgrade_state_snapshot_ref(root)?;
        let outcome = molten_catalog_upgrades_core::migrations::prior_cutover_outcome(task, &prior_task_id);
        return record_execution(root, (&plan, task), ("cutover", &before_state_ref), outcome);
    }
    let before_state_ref = shelf::upgrade_state_snapshot_ref(root)?;
    debug_assert!(!before_state_ref.is_empty());
    let outcome = task_outcome(root, ledger_root, &plan, task)?;
    record_execution(root, (&plan, task), (&task.kind, &before_state_ref), outcome)
}

/// Binds a denial's no-mutation boundary (operation and state before), stores the receipt, and
/// marks the task done when it passed.
fn record_execution(
    root: &UpgradeStore,
    (plan, task): (&UpgradePlan, &UpgradeTask),
    (operation, before_state_ref): (&str, &str),
    mut outcome: TaskOutcome,
) -> Result<UpgradeTaskExecution> {
    let mut refs = molten_catalog_upgrades_core::migrations::task_refs(task);
    molten_catalog_upgrades_core::migrations::bind_denial_boundary(
        molten_catalog_upgrades_core::migrations::DenialBoundaryContext {
            operation,
            before_state_ref,
        },
        &mut outcome,
        &mut refs,
        || shelf::upgrade_state_snapshot_ref(root),
    )?;
    let receipt_value = molten_catalog_upgrades_core::migrations::task_receipt_value(plan, task, &outcome, &refs)?;
    let receipt = super::lifecycle::issue_receipt(root, &receipt_value)?;
    debug_assert!(!receipt.receipt_ref.is_empty());
    debug_assert!(!plan.plan_ref.is_empty());
    if receipt.decision == "pass" {
        shelf::write_status(root, plan, shelf::TaskReceiptRef {
            task_id: &task.task_id,
            receipt_ref: &receipt.receipt_ref,
        })?;
    }
    Ok(UpgradeTaskExecution {
        plan_ref: plan.plan_ref.clone(),
        task_id: task.task_id.clone(),
        task_kind: task.kind.clone(),
        receipt,
    })
}

fn task_outcome(
    root: &UpgradeStore,
    ledger_root: &Path,
    plan: &UpgradePlan,
    task: &UpgradeTask,
) -> Result<TaskOutcome> {
    match molten_catalog_upgrades_core::migrations::resolve_task(task)? {
        TaskResolution::Decided(outcome) => Ok(outcome),
        TaskResolution::CompatibilityAlias => alias_outcome(root, plan, task),
        TaskResolution::MoveName => move_outcome(root, plan, task),
        TaskResolution::Cutover => {
            let mut completion = StoredCompletion { root, plan };
            molten_catalog_upgrades_core::migrations::evaluate_cutover_readiness(plan, task, &mut completion)
        }
        TaskResolution::Cleanup => cleanup_outcome(root, ledger_root, task),
        TaskResolution::DrainSessions => drain_outcome(ledger_root, plan, task),
    }
}

fn alias_outcome(root: &UpgradeStore, plan: &UpgradePlan, task: &UpgradeTask) -> Result<TaskOutcome> {
    let to_ref = molten_catalog_upgrades_core::migrations::alias_target(task)?;
    let pointer = molten_catalog_upgrades_core::migrations::pending_pointer_value(
        task,
        molten_catalog_upgrades_core::migrations::PendingPointerSpec {
            plan_ref: &plan.plan_ref,
            pointer_kind: "alias",
            artifact_ref: to_ref,
            previous_ref: task.from_ref.as_deref(),
        },
    )?;
    shelf::publish_pointer(root, &task.subject, &values::io(&pointer)?)?;
    Ok(molten_catalog_upgrades_core::migrations::alias_published())
}

fn move_outcome(root: &UpgradeStore, plan: &UpgradePlan, task: &UpgradeTask) -> Result<TaskOutcome> {
    let (from_ref, to_ref) = molten_catalog_upgrades_core::migrations::move_refs(task)?;
    let current = super::lifecycle::read_name_pointer(root, &task.subject)?;
    let current_ref = current.as_ref().map(|pointer| pointer.artifact_ref.as_str());
    if let Some(conflict) = molten_catalog_upgrades_core::migrations::move_conflict(task, current_ref, from_ref) {
        return Ok(conflict);
    }
    let pointer = molten_catalog_upgrades_core::migrations::pending_pointer_value(
        task,
        molten_catalog_upgrades_core::migrations::PendingPointerSpec {
            plan_ref: &plan.plan_ref,
            pointer_kind: "name",
            artifact_ref: to_ref,
            previous_ref: Some(from_ref),
        },
    )?;
    shelf::publish_pointer(root, &task.subject, &values::io(&pointer)?)?;
    Ok(molten_catalog_upgrades_core::migrations::move_published())
}

fn cleanup_outcome(root: &UpgradeStore, ledger_root: &Path, task: &UpgradeTask) -> Result<TaskOutcome> {
    if let Some(denial) = molten_catalog_upgrades_core::migrations::cleanup_evidence_denial(task) {
        return Ok(denial);
    }
    let cleanup_ref = molten_catalog_upgrades_core::migrations::cleanup_target(task);
    let cleanup = super::walks::cleanup_admission(root, ledger_root, cleanup_ref)?;
    let admission = if cleanup.decision == "pass" {
        molten_catalog_upgrades_core::migrations::CleanupAdmission::Admitted
    } else {
        molten_catalog_upgrades_core::migrations::CleanupAdmission::Denied
    };
    Ok(molten_catalog_upgrades_core::migrations::cleanup_outcome(admission, &cleanup.receipt_ref))
}

/// Reads each gate receipt the drain task names from the ledger; an unreadable one denies.
fn drain_outcome(ledger_root: &Path, plan: &UpgradePlan, task: &UpgradeTask) -> Result<TaskOutcome> {
    let evidence_refs = molten_catalog_upgrades_core::migrations::protocol_drain_evidence_refs(task)?;
    let mut unread_diagnostics = Vec::new();
    let mut gate_evidence = Vec::new();
    for evidence_ref in &evidence_refs {
        match read_drain_gate(ledger_root, evidence_ref) {
            Ok(gate) => {
                let label = "upgrade protocol drain gate evidence";
                molten_preserves_core::bounded::push(&mut gate_evidence, gate, MAX_UPGRADE_REFS, label)?;
            }
            Err(diagnostic) => {
                let label = "upgrade protocol drain diagnostics";
                molten_preserves_core::bounded::push(
                    &mut unread_diagnostics,
                    diagnostic,
                    MAX_UPGRADE_DIAGNOSTICS,
                    label,
                )?;
            }
        }
    }
    debug_assert_eq!(gate_evidence.len().saturating_add(unread_diagnostics.len()), evidence_refs.len());
    debug_assert!(gate_evidence.len() <= evidence_refs.len());
    let outcome = molten_catalog_upgrades_core::migrations::drain_outcome(
        plan,
        task,
        &evidence_refs,
        &gate_evidence,
        unread_diagnostics,
    )?;
    Ok(outcome)
}

fn read_drain_gate(ledger_root: &Path, evidence_ref: &str) -> Result<ProtocolDrainGateEvidence, String> {
    let value = crate::journal::read_artifact(ledger_root, evidence_ref)
        .map_err(|error| format!("protocol drain evidence {evidence_ref} is not readable from ledger: {error}"))?;
    let packed = values::packed(&value).map_err(|error| {
        format!("protocol drain evidence {evidence_ref} is not a protocol session gate receipt: {error}")
    })?;
    molten_catalog_upgrades_core::migrations::drain_gate_evidence(evidence_ref, &packed)
}

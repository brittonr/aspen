//! Session creation, name pointers, receipt-backed status, and rollback over the upgrade store.

use super::*;

type Failure = crate::failures::Failure;
type NamePointerInput<'a> = molten_catalog_upgrades_core::migrations::NamePointerInput<'a>;
type PackedValue = molten_preserves_core::model::PackedValue;
type Result<T, E = Failure> = std::result::Result<T, E>;
type UpgradeStore = crate::local_store::UpgradeStoreRoot;

const MAX_UPGRADE_TASKS: u64 = molten_catalog_upgrades_core::migrations::MAX_UPGRADE_TASKS;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradeSessionCreated {
    pub plan: UpgradePlan,
    pub receipt: UpgradeReceipt,
}

/// Parses and stores a kernel-issued receipt.
pub(super) fn issue_receipt(root: &UpgradeStore, receipt_value: &PackedValue) -> Result<UpgradeReceipt> {
    let receipt = values::issued_receipt(receipt_value)?;
    shelf::store_receipt(root, &receipt.value)?;
    Ok(receipt)
}

pub fn create_session(root: &UpgradeStore, plan_value: &IoValue) -> Result<UpgradeSessionCreated> {
    shelf::ensure_dirs(root)?;
    let plan = values::parse_upgrade_plan(plan_value)?;
    molten_catalog_upgrades_core::migrations::admit_session(&plan)?;
    shelf::publish_plan(root, &plan.plan_ref, plan_value)?;
    let receipt = issue_receipt(root, &molten_catalog_upgrades_core::migrations::session_receipt_value(&plan)?)?;
    Ok(UpgradeSessionCreated { plan, receipt })
}

pub type NamePointerTarget<'a> = molten_catalog_upgrades_core::migrations::NamePointerTarget<'a>;
pub type PlanTaskKey<'a> = molten_catalog_upgrades_core::migrations::PlanTaskKey<'a>;

pub fn set_name_pointer(root: &UpgradeStore, target: NamePointerTarget<'_>) -> Result<UpgradeReceipt> {
    shelf::ensure_dirs(root)?;
    molten_catalog_upgrades_core::migrations::validate_name_pointer_target(target)?;
    let previous = read_name_pointer(root, target.name)?.map(|pointer| pointer.artifact_ref);
    let receipt_value = molten_catalog_upgrades_core::migrations::name_pointer_receipt_value(target.artifact_ref)?;
    let receipt = values::issued_receipt(&receipt_value)?;
    let pointer = molten_catalog_upgrades_core::migrations::name_pointer_value(&NamePointerInput {
        name: target.name,
        pointer_kind: "name",
        artifact_ref: target.artifact_ref,
        previous_ref: previous.as_deref(),
        receipt_ref: &receipt.receipt_ref,
    })?;
    // The receipt is published before the pointer it justifies, so a pointer never names a missing
    // receipt.
    shelf::store_receipt(root, &receipt.value)?;
    shelf::publish_pointer(root, target.name, &values::io(&pointer)?)?;
    Ok(receipt)
}

pub fn read_name_pointer(root: &UpgradeStore, name: &str) -> Result<Option<NamePointer>> {
    let path = shelf::name_pointer_path(name)?;
    if root.root().entry_kind_optional(&path)?.is_none() {
        return Ok(None);
    }
    values::parse_name_pointer(&shelf::read_store_preserves(root, &path)?).map(Some)
}

pub(super) fn read_plan(root: &UpgradeStore, plan_ref: &str) -> Result<UpgradePlan> {
    molten_catalog_upgrades_core::migrations::validate_ref(
        plan_ref,
        molten_preserves_core::view::FieldLabel("upgrade plan ref"),
    )?;
    values::parse_upgrade_plan(&shelf::read_store_preserves(root, &shelf::plan_path(plan_ref)?)?)
}

pub fn status(root: &UpgradeStore, plan_ref: &str) -> Result<UpgradeStatus> {
    let plan = read_plan(root, plan_ref)?;
    molten_preserves_core::bounded::ensure_count_at_most(plan.tasks.len(), MAX_UPGRADE_TASKS, "upgrade plan tasks")?;
    let mut tasks = Vec::with_capacity(plan.tasks.len());
    let mut remaining_task_ids = Vec::new();
    for task in &plan.tasks {
        let receipt_ref = shelf::read_status_receipt_ref(root, &plan, &task.task_id)?;
        let is_task_done = receipt_ref.is_some();
        if !is_task_done {
            let label = "upgrade remaining tasks";
            molten_preserves_core::bounded::push(
                &mut remaining_task_ids,
                task.task_id.clone(),
                MAX_UPGRADE_TASKS,
                label,
            )?;
        }
        let entry = UpgradeTaskStatus {
            task_id: task.task_id.clone(),
            kind: task.kind.clone(),
            done: is_task_done,
            receipt_ref,
        };
        molten_preserves_core::bounded::push(&mut tasks, entry, MAX_UPGRADE_TASKS, "upgrade task status entries")?;
    }
    debug_assert_eq!(tasks.len(), plan.tasks.len());
    debug_assert!(remaining_task_ids.len() <= tasks.len());
    Ok(UpgradeStatus {
        plan_ref: plan.plan_ref,
        session_id: plan.session_id,
        tasks,
        remaining_task_ids,
    })
}

/// Rolls a reversible task's metadata back to its from ref; irreversible effects deny.
pub fn rollback_task(root: &UpgradeStore, task_key: PlanTaskKey<'_>) -> Result<UpgradeReceipt> {
    shelf::ensure_dirs(root)?;
    let plan = read_plan(root, task_key.plan_ref)?;
    let task = plan.task(task_key.task_id)?;
    let reversal = molten_catalog_upgrades_core::migrations::rollback_decision(&plan.plan_ref, task)?;
    if let Some(pointer) = &reversal.pointer {
        shelf::publish_pointer(root, &task.subject, &values::io(pointer)?)?;
    }
    let receipt_value =
        molten_catalog_upgrades_core::migrations::rollback_receipt_value(&plan, task, &reversal.outcome)?;
    issue_receipt(root, &receipt_value)
}

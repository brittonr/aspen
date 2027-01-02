//! The capability-rooted upgrade store: plans, receipts, name pointers and task status.

// r[impl molten.upgrades.capability_rooted_store]
// Every upgrades-store read, scan and write goes through the held store capability: relative
// locators, no-follow leaf access, and staged publication. The operator-selected root is the only
// ambient path.

use molten_preserves_core::bounded::VecSink;

use super::*;

type Failure = crate::failures::Failure;
type Result<T, E = Failure> = std::result::Result<T, E>;
type StoreLocator = crate::local_store::Locator;
type StoreMemberKind = crate::local_store::MemberKind;
type UpgradeStore = crate::local_store::UpgradeStoreRoot;

const MAX_UPGRADE_POINTERS: u64 = molten_catalog_upgrades_core::migrations::MAX_UPGRADE_POINTERS;

/// The store directories whose contents a denial must leave unchanged.
const UPGRADE_STATE_SNAPSHOT_DIRS: &[&str] = &["plans", "names", "status"];

/// Visits every regular member under `dir_name`, depth first. Links and other entry kinds are
/// refused.
fn visit_store_members(
    root: &UpgradeStore,
    dir_name: &str,
    visit: &mut impl FnMut(&StoreLocator) -> Result<bool>,
) -> Result<()> {
    let store = root.root();
    let start = StoreLocator::parse(dir_name)?;
    if store.entry_kind_optional(&start)?.is_none() {
        return Ok(());
    }
    let mut pending_dirs = vec![start];
    let mut scanned_entries = 0usize;
    while let Some(current_dir) = pending_dirs.pop() {
        for member in store.list_entries(&current_dir)? {
            scanned_entries = scanned_entries
                .checked_add(1)
                .ok_or_else(|| Failure::invalid_harness("upgrade store scan count overflow"))?;
            molten_preserves_core::bounded::ensure_count_at_most(
                scanned_entries,
                MAX_UPGRADE_POINTERS,
                "upgrade store scan entries",
            )?;
            match member.kind {
                StoreMemberKind::Directory => {
                    let label = "upgrade store scan dirs";
                    molten_preserves_core::bounded::push(&mut pending_dirs, member.path, MAX_UPGRADE_POINTERS, label)?;
                }
                StoreMemberKind::File if !visit(&member.path)? => return Ok(()),
                StoreMemberKind::File => {}
                StoreMemberKind::Symlink | StoreMemberKind::Other => {
                    return Err(Failure::invalid_harness(format!(
                        "upgrade store member {} is not a regular file or directory",
                        member.path.display()
                    )));
                }
            }
        }
    }
    debug_assert!(pending_dirs.is_empty());
    debug_assert!(u64::try_from(scanned_entries).is_ok_and(|count| count <= MAX_UPGRADE_POINTERS));
    Ok(())
}

/// The identity of the plans, names and status the store holds.
pub(super) fn upgrade_state_snapshot_ref(root: &UpgradeStore) -> Result<String> {
    let mut entries = Vec::new();
    for dir_name in UPGRADE_STATE_SNAPSHOT_DIRS {
        collect_upgrade_state_snapshot_entries(root, dir_name, &mut entries)?;
    }
    Ok(molten_catalog_upgrades_core::migrations::state_snapshot_ref(entries))
}

fn collect_upgrade_state_snapshot_entries(
    root: &UpgradeStore,
    dir_name: &str,
    entries: &mut impl VecSink<(String, String)>,
) -> Result<()> {
    visit_store_members(root, dir_name, &mut |path| {
        let content_ref = molten_catalog_upgrades_core::migrations::state_file_ref(&root.root().read_to_string(path)?);
        let label = "upgrade state snapshot entries";
        molten_preserves_core::bounded::push(entries, (path.display(), content_ref), MAX_UPGRADE_POINTERS, label)?;
        Ok(true)
    })
}

pub(super) struct TaskReceiptRef<'a> {
    pub(super) task_id: &'a str,
    pub(super) receipt_ref: &'a str,
}

pub(super) fn write_status(root: &UpgradeStore, plan: &UpgradePlan, status: TaskReceiptRef<'_>) -> Result<()> {
    molten_catalog_upgrades_core::migrations::validate_ref(
        status.receipt_ref,
        molten_preserves_core::view::FieldLabel("upgrade task status receipt ref"),
    )?;
    root.root().publish(
        &status_path(molten_catalog_upgrades_core::migrations::StatusMemberKey {
            session_id: &plan.session_id,
            task_id: status.task_id,
        })?,
        status.receipt_ref.as_bytes(),
    )
}

/// The receipt completing `task_id`: the status member's receipt, when it is stored, passed, and
/// names this plan and task.
pub(super) fn read_status_receipt_ref(
    root: &UpgradeStore,
    plan: &UpgradePlan,
    task_id: &str,
) -> Result<Option<String>> {
    let path = status_path(molten_catalog_upgrades_core::migrations::StatusMemberKey {
        session_id: &plan.session_id,
        task_id,
    })?;
    if root.root().entry_kind_optional(&path)?.is_none() {
        return Ok(None);
    }
    let receipt_ref = root.root().read_to_string(&path)?;
    molten_catalog_upgrades_core::migrations::validate_ref(
        &receipt_ref,
        molten_preserves_core::view::FieldLabel("upgrade task status receipt ref"),
    )?;
    debug_assert!(!receipt_ref.is_empty());
    let Ok(receipt) = read_stored_receipt(root, &receipt_ref) else {
        return Ok(None);
    };
    debug_assert_eq!(receipt.receipt_ref, receipt_ref);
    let is_complete = molten_catalog_upgrades_core::migrations::receipt_completes_task(
        &receipt,
        molten_catalog_upgrades_core::migrations::PlanTaskKey {
            plan_ref: &plan.plan_ref,
            task_id,
        },
    );
    Ok(is_complete.then_some(receipt_ref))
}

pub(super) fn read_stored_receipt(root: &UpgradeStore, receipt_ref: &str) -> Result<UpgradeReceipt> {
    molten_catalog_upgrades_core::migrations::validate_ref(
        receipt_ref,
        molten_preserves_core::view::FieldLabel("upgrade stored receipt ref"),
    )?;
    let receipt = super::values::parse_upgrade_receipt(&read_store_preserves(root, &receipt_path(receipt_ref)?)?)?;
    if receipt.receipt_ref == receipt_ref {
        Ok(receipt)
    } else {
        Err(Failure::invalid_harness(format!(
            "upgrade stored receipt hash mismatch: expected {receipt_ref}, got {}",
            receipt.receipt_ref
        )))
    }
}

pub(super) fn read_name_pointers(root: &UpgradeStore) -> Result<Vec<NamePointer>> {
    let mut pointers = Vec::new();
    visit_store_members(root, "names", &mut |path| {
        let pointer = super::values::parse_name_pointer(&read_store_preserves(root, path)?)?;
        molten_preserves_core::bounded::push(&mut pointers, pointer, MAX_UPGRADE_POINTERS, "upgrade name pointers")?;
        Ok(true)
    })?;
    Ok(pointers)
}

pub(super) struct StoreDir<'a>(pub(super) &'a str);

pub(super) fn store_text_contains_ref(root: &UpgradeStore, dir_name: StoreDir<'_>, target_ref: &str) -> Result<bool> {
    let mut is_found = false;
    visit_store_members(root, dir_name.0, &mut |path| {
        is_found = root.root().read_to_string(path)?.contains(target_ref);
        Ok(!is_found)
    })?;
    Ok(is_found)
}

pub(super) fn ensure_dirs(root: &UpgradeStore) -> Result<()> {
    for dir_name in ["plans", "receipts", "names", "status"] {
        root.root().create_dir_all(&StoreLocator::parse(dir_name)?)?;
    }
    Ok(())
}

/// Plans and receipts are content-addressed: publication never replaces a member, and an existing
/// member must already hold the same bytes.
fn publish_immutable(root: &UpgradeStore, path: &StoreLocator, value: &IoValue) -> Result<()> {
    let text = crate::codec::to_text(value)?;
    let store = root.root();
    if store.entry_kind_optional(path)?.is_none() {
        match store.publish_new(path, text.as_bytes()) {
            Ok(()) => return Ok(()),
            // A concurrent publisher may have created it; the comparison below decides.
            Err(error) if store.entry_kind_optional(path)?.is_none() => return Err(error),
            Err(_) => {}
        }
    }
    if store.read(path)? == text.as_bytes() {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!(
            "upgrade store member {} already holds different content",
            path.display()
        )))
    }
}

/// Name pointers are replaced in one step: across a crash a pointer holds its previous or its new
/// value.
pub(super) fn publish_pointer(root: &UpgradeStore, name: &str, pointer: &IoValue) -> Result<()> {
    root.root().publish(&name_pointer_path(name)?, crate::codec::to_text(pointer)?.as_bytes())
}

pub(super) fn read_store_preserves(root: &UpgradeStore, path: &StoreLocator) -> Result<IoValue> {
    crate::codec::parse_text(&root.root().read_to_string(path)?)
}

pub(super) fn publish_plan(root: &UpgradeStore, plan_ref: &str, plan_value: &IoValue) -> Result<()> {
    publish_immutable(root, &plan_path(plan_ref)?, plan_value)
}

pub(super) fn store_receipt(root: &UpgradeStore, receipt_value: &IoValue) -> Result<()> {
    let receipt_ref = crate::codec::canonical_hash(receipt_value)?;
    publish_immutable(root, &receipt_path(&receipt_ref)?, receipt_value)
}

pub(super) fn plan_path(plan_ref: &str) -> Result<StoreLocator> {
    StoreLocator::parse(&molten_catalog_upgrades_core::migrations::plan_member(plan_ref)?)
}

fn receipt_path(receipt_ref: &str) -> Result<StoreLocator> {
    StoreLocator::parse(&molten_catalog_upgrades_core::migrations::receipt_member(receipt_ref)?)
}

pub(super) fn name_pointer_path(name: &str) -> Result<StoreLocator> {
    StoreLocator::parse(&molten_catalog_upgrades_core::migrations::name_pointer_member(name)?)
}

pub(super) fn status_path(key: molten_catalog_upgrades_core::migrations::StatusMemberKey<'_>) -> Result<StoreLocator> {
    StoreLocator::parse(&molten_catalog_upgrades_core::migrations::status_member(key)?)
}

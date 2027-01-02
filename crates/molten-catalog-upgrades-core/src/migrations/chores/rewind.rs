//! Rollback: only reversible metadata moves back; irreversible effects stay and deny.

use molten_preserves_core::model::*;

use crate::failure::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// A rollback decision and the pointer the shell republishes, if the task kind moved one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reversal {
    pub outcome: TaskOutcome,
    pub pointer: Option<PackedValue>,
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn rollback_decision(plan_ref: &str, task: &UpgradeTask) -> Result<Reversal> {
    let is_irreversible_task = matches!(task.kind.as_str(), "migrate-storage" | "cleanup" | "install-protocol-bridge");
    if is_irreversible_task || !task.reversible {
        let diagnostic = format!("task {} kind {} is not reversible", task.task_id, task.kind);
        return Ok(Reversal {
            outcome: TaskOutcome::deny(vec![diagnostic], vec![
                ("reversible-metadata-only", "fail"),
                ("irreversible-effects-preserved", "pass"),
            ]),
            pointer: None,
        });
    }
    let Some(from_ref) = task.from_ref.as_deref() else {
        return Ok(Reversal {
            outcome: TaskOutcome::deny(vec![format!("task {} has no rollback ref", task.task_id)], vec![(
                "rollback-ref",
                "fail",
            )]),
            pointer: None,
        });
    };
    let rollback_receipt_ref = local_ref(crate::migrations::LocalRefSpec {
        kind: "upgrade-rollback-pending",
        plan_ref: plan_ref,
        task_id: &task.task_id,
    });
    let pointer = name_pointer_value(&NamePointerInput {
        name: &task.subject,
        pointer_kind: "name",
        artifact_ref: from_ref,
        previous_ref: task.to_ref.as_deref(),
        receipt_ref: &rollback_receipt_ref,
    })?;
    let is_pointer_task =
        matches!(task.kind.as_str(), "move-name" | "compatibility-alias" | "cutover" | "rollback-pointer");
    debug_assert!(task.reversible);
    debug_assert!(!from_ref.is_empty());
    Ok(Reversal {
        outcome: TaskOutcome::pass(vec![("reversible-metadata-only", "pass"), ("rollback-pointer", "pass")]),
        pointer: is_pointer_task.then_some(pointer),
    })
}

//! Task shape admission: ids, kinds, refs, and the from/to and reversibility each kind needs.

use alloc::collections::*;

use crate::failure::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The fields every task form shares, borrowed for admission.
struct TaskFields<'a> {
    task_id: &'a str,
    kind: &'a str,
    subject: &'a str,
    from_ref: Option<&'a str>,
    to_ref: Option<&'a str>,
    precondition_refs: &'a [String],
    postcondition_refs: &'a [String],
    reversible: bool,
}

pub(crate) fn validate_task_input(task: &UpgradeTaskInput) -> Result<()> {
    validate_fields(&TaskFields {
        task_id: &task.task_id,
        kind: &task.kind,
        subject: &task.subject,
        from_ref: task.from_ref.as_deref(),
        to_ref: task.to_ref.as_deref(),
        precondition_refs: &task.precondition_refs,
        postcondition_refs: &task.postcondition_refs,
        reversible: task.reversible,
    })
}

pub(crate) fn validate_task(task: &UpgradeTask) -> Result<()> {
    validate_fields(&TaskFields {
        task_id: &task.task_id,
        kind: &task.kind,
        subject: &task.subject,
        from_ref: task.from_ref.as_deref(),
        to_ref: task.to_ref.as_deref(),
        precondition_refs: &task.precondition_refs,
        postcondition_refs: &task.postcondition_refs,
        reversible: task.reversible,
    })
}

fn validate_fields(task: &TaskFields<'_>) -> Result<()> {
    codec::require_non_empty(task.task_id, codec::FieldLabel("upgrade task id"))?;
    codec::require_non_empty(task.subject, codec::FieldLabel("upgrade task subject"))?;
    validate_task_kind(task.kind)?;
    codec::REFS.validate_optional_ref(task.from_ref, "upgrade task from ref")?;
    codec::REFS.validate_optional_ref(task.to_ref, "upgrade task to ref")?;
    codec::REFS.validate_refs(task.precondition_refs, "upgrade task precondition ref")?;
    codec::REFS.validate_refs(task.postcondition_refs, "upgrade task postcondition ref")?;
    validate_task_shape(task)
}

fn validate_task_shape(task: &TaskFields<'_>) -> Result<()> {
    let has_both_refs = task.from_ref.is_some() && task.to_ref.is_some();
    match task.kind {
        "move-name"
        | "compatibility-alias"
        | "cutover"
        | "rollback-pointer"
        | "replace-artifact"
        | "migrate-schema"
        | "update-policy"
        | "update-handler-profile"
        | "update-handler-policy"
        | "install-protocol-bridge"
            if !has_both_refs =>
        {
            Err(KernelError::invalid_harness(format!("upgrade task kind {} requires from/to refs", task.kind)))
        }
        "migrate-storage" if !has_both_refs => {
            Err(KernelError::invalid_harness("storage migration upgrade task requires recipe/source refs"))
        }
        "migrate-storage" if task.reversible => {
            Err(KernelError::invalid_harness("storage migration upgrade task cannot claim reversible rollback"))
        }
        "cleanup" if task.from_ref.is_none() && task.to_ref.is_none() => {
            Err(KernelError::invalid_harness("cleanup upgrade task requires an artifact ref"))
        }
        _ => {
            debug_assert!(!task.kind.is_empty());
            debug_assert!(task.kind != "migrate-storage" || !task.reversible);
            Ok(())
        }
    }
}

/// Denies a kind outside [`SUPPORTED_TASK_KINDS`].
pub(crate) fn validate_task_kind(kind: &str) -> Result<()> {
    if SUPPORTED_TASK_KINDS.contains(&kind) {
        Ok(())
    } else {
        Err(unsupported_kind(kind))
    }
}

pub(crate) fn unsupported_kind(kind: &str) -> KernelError {
    KernelError::invalid_harness(format!(
        "unsupported upgrade task kind {kind}; expected one of {SUPPORTED_TASK_KINDS:?}"
    ))
}

/// The sorted, distinct refs a task binds: from, to, preconditions and postconditions.
pub fn task_refs(task: &UpgradeTask) -> Vec<String> {
    let mut refs = BTreeSet::new();
    refs.extend(task.from_ref.iter().cloned());
    refs.extend(task.to_ref.iter().cloned());
    refs.extend(task.precondition_refs.iter().cloned());
    refs.extend(task.postcondition_refs.iter().cloned());
    refs.into_iter().collect()
}

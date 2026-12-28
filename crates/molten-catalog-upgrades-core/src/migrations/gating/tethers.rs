//! The refs a session drain binds: its gate evidence refs, the protocol refs a gate must be for,
//! and the affected and compatibility bindings of the task's from and to refs.

use alloc::collections::*;

use molten_preserves_core::bounded::VecSink;

use crate::failure::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The task's precondition and postcondition refs, sorted and distinct: the gate receipts to read.
pub fn protocol_drain_evidence_refs(task: &UpgradeTask) -> Result<Vec<String>> {
    let mut refs = BTreeSet::new();
    refs.extend(task.precondition_refs.iter().cloned());
    refs.extend(task.postcondition_refs.iter().cloned());
    let refs: Vec<String> = refs.into_iter().collect();
    codec::REFS.validate_refs(&refs, "upgrade protocol drain evidence ref")?;
    Ok(refs)
}

/// The protocol refs a drain gate must be for: the task's from ref, else a canonical subject, else
/// the compatibility old refs, else the affected refs.
pub(crate) fn expected_protocol_refs(input: &UpgradeDrainReadinessInput<'_>) -> Result<Vec<String>> {
    let mut refs = BTreeSet::new();
    if let Some(from_ref) = input.from_ref {
        refs.insert(from_ref.to_string());
    } else if codec::is_canonical_ref(input.subject) {
        refs.insert(input.subject.to_string());
    } else {
        refs.extend(input.compatibility_old_refs.iter().cloned());
        if refs.is_empty() {
            refs.extend(input.affected_refs.iter().cloned());
        }
    }
    if refs.is_empty() {
        return Err(KernelError::invalid_harness("drain-sessions task has no protocol ref binding"));
    }
    let refs: Vec<String> = refs.into_iter().collect();
    codec::REFS.validate_refs(&refs, "upgrade protocol drain expected protocol ref")?;
    Ok(refs)
}

pub(crate) fn push_drain_diagnostic(diagnostics: &mut impl VecSink<String>, diagnostic: String) -> Result<()> {
    codec::push(diagnostics, diagnostic, MAX_UPGRADE_DIAGNOSTICS, "upgrade protocol drain diagnostics")
}

/// Whether the task's from and to refs are among the plan's affected refs; diagnoses each one that
/// is not.
pub(crate) fn note_affected_ref_binding(
    input: &UpgradeDrainReadinessInput<'_>,
    diagnostics: &mut impl VecSink<String>,
) -> Result<bool> {
    let bindings = [
        (input.from_ref, "from", input.affected_refs),
        (input.to_ref, "to", input.affected_refs),
    ];
    note_bindings(input.task_id, &bindings, diagnostics, |task_id, side, value_ref| {
        format!("upgrade drain task {task_id} {side} ref {value_ref} is not in affected refs")
    })
}

/// Whether the task's from ref is a compatibility old ref and its to ref a compatibility new ref;
/// diagnoses each stale binding.
pub(crate) fn note_compatibility_ref_binding(
    input: &UpgradeDrainReadinessInput<'_>,
    diagnostics: &mut impl VecSink<String>,
) -> Result<bool> {
    let bindings = [
        (input.from_ref, "from", input.compatibility_old_refs),
        (input.to_ref, "to", input.compatibility_new_refs),
    ];
    note_bindings(input.task_id, &bindings, diagnostics, |task_id, side, value_ref| {
        let window = if side == "from" { "old" } else { "new" };
        format!(
            "stale compatibility ref: upgrade drain task {task_id} {side} ref {value_ref} is not in compatibility {window} refs"
        )
    })
}

/// Checks each `(ref, side, admitted refs)` binding, diagnosing an unbound ref with `message`.
fn note_bindings(
    task_id: &str,
    bindings: &[(Option<&str>, &str, &[String])],
    diagnostics: &mut impl VecSink<String>,
    message: impl Fn(&str, &str, &str) -> String,
) -> Result<bool> {
    let mut is_bound = true;
    for (value_ref, side, admitted) in bindings {
        let Some(value_ref) = value_ref else {
            continue;
        };
        if !admitted.iter().any(|admitted_ref| admitted_ref == value_ref) {
            push_drain_diagnostic(diagnostics, message(task_id, side, value_ref))?;
            is_bound = false;
        }
    }
    Ok(is_bound)
}

pub(crate) fn validate_drain_input(input: &UpgradeDrainReadinessInput<'_>) -> Result<()> {
    codec::require_non_empty(input.task_id, "upgrade drain task id")?;
    codec::require_non_empty(input.subject, "upgrade drain task subject")?;
    codec::REFS.validate_optional_ref(input.from_ref, "upgrade drain task from ref")?;
    codec::REFS.validate_optional_ref(input.to_ref, "upgrade drain task to ref")?;
    codec::REFS.validate_refs(input.affected_refs, "upgrade drain affected ref")?;
    codec::REFS.validate_refs(input.compatibility_old_refs, "upgrade drain compatibility old ref")?;
    codec::REFS.validate_refs(input.compatibility_new_refs, "upgrade drain compatibility new ref")?;
    codec::REFS.validate_refs(input.evidence_refs, "upgrade drain evidence ref")?;
    for gate in input.gate_evidence {
        codec::validate_ref(&gate.gate_ref, "upgrade drain gate ref")?;
        codec::validate_ref(&gate.protocol_ref, "upgrade drain gate protocol ref")?;
        codec::REFS.validate_refs(&gate.terminal_state_refs, "upgrade drain gate terminal state ref")?;
    }
    Ok(())
}

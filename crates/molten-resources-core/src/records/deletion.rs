//! Deletion gate: owner refs, finalizers, pins, retention holds, and deletion authority.

use super::MAX_DELETION_FACT_BYTES;
use super::MAX_EVIDENCE_REFS;
use super::MAX_FINALIZERS;
use super::MAX_OWNER_REFS;
use super::model::DeletionDecision;
use super::model::DeletionGateInput;
use crate::checks::ensure_count_at_most;
use crate::error::ResourceError;
use crate::error::Result;

/// Blockers a deletion gate cleared and those it could not.
struct Blockers {
    cleared: Vec<String>,
    unresolved: Vec<String>,
}

/// Evaluate deletion eligibility from owner refs, finalizers, pins, retention, and authority.
// r[impl molten.lifecycle.gc_cleanup_gates.bounded_facts]
pub fn evaluate_deletion_gate(input: &DeletionGateInput) -> Result<DeletionDecision> {
    validate_deletion_gate_facts(input)?;
    let mut blockers = Blockers {
        cleared: Vec::with_capacity(
            input.owner_refs.len() + input.finalizers.len() + input.deletion_authority_refs.len(),
        ),
        unresolved: Vec::with_capacity(
            input.owner_refs.len()
                + input.finalizers.len()
                + input.pin_refs.len()
                + input.retention_policy_refs.len()
                + 1,
        ),
    };
    collect_owner_blockers(input, &mut blockers);
    collect_finalizer_blockers(input, &mut blockers);
    collect_hold_blockers(input, &mut blockers);
    collect_authority_blockers(input, &mut blockers);
    let is_ready = blockers.unresolved.is_empty();
    let decision = if is_ready { "deletion-ready" } else { "blocked" };
    Ok(DeletionDecision {
        decision: decision.to_string(),
        diagnostics: if is_ready {
            blockers.cleared.clone()
        } else {
            blockers.unresolved.clone()
        },
        cleared_blockers: blockers.cleared,
        unresolved_blockers: blockers.unresolved,
    })
}

/// Admission must precede formatting or cloning any caller-supplied fact.
fn validate_deletion_gate_facts(input: &DeletionGateInput) -> Result<()> {
    for (subject, count, maximum) in [
        ("deletion gate owner refs", input.owner_refs.len(), MAX_OWNER_REFS),
        ("deletion gate finalizers", input.finalizers.len(), MAX_FINALIZERS),
        (
            "deletion gate finalizer cleanup receipts",
            input.finalizer_cleanup_receipts.len(),
            MAX_EVIDENCE_REFS,
        ),
        ("deletion gate live owner refs", input.live_owner_refs.len(), MAX_EVIDENCE_REFS),
        ("deletion gate pin refs", input.pin_refs.len(), MAX_EVIDENCE_REFS),
        ("deletion gate retention policy refs", input.retention_policy_refs.len(), MAX_EVIDENCE_REFS),
        ("deletion gate deletion authority refs", input.deletion_authority_refs.len(), MAX_EVIDENCE_REFS),
    ] {
        ensure_count_at_most(subject, count, maximum)?;
    }
    let facts = core::iter::once(input.resource_ref.as_str())
        .chain(
            input
                .owner_refs
                .iter()
                .flat_map(|owner| [owner.resource_ref.as_str(), owner.resource_type.as_str()]),
        )
        .chain(input.finalizers.iter().map(String::as_str))
        .chain(input.finalizer_cleanup_receipts.iter().map(String::as_str))
        .chain(input.live_owner_refs.iter().map(String::as_str))
        .chain(input.pin_refs.iter().map(String::as_str))
        .chain(input.retention_policy_refs.iter().map(String::as_str))
        .chain(input.deletion_authority_refs.iter().map(String::as_str));
    if facts.into_iter().any(|fact| fact.len() > MAX_DELETION_FACT_BYTES) {
        return Err(ResourceError::DeletionFactTooLarge {
            maximum: MAX_DELETION_FACT_BYTES,
        });
    }
    Ok(())
}

fn collect_owner_blockers(input: &DeletionGateInput, blockers: &mut Blockers) {
    for owner_ref in &input.owner_refs {
        if input.live_owner_refs.contains(&owner_ref.resource_ref) {
            blockers
                .unresolved
                .push(format!("live owner ref: {} (type: {})", owner_ref.resource_ref, owner_ref.resource_type));
        } else {
            blockers.cleared.push(format!("owner ref: {}", owner_ref.resource_ref));
        }
    }
}

fn collect_finalizer_blockers(input: &DeletionGateInput, blockers: &mut Blockers) {
    for finalizer in &input.finalizers {
        let has_cleanup = input.finalizer_cleanup_receipts.iter().any(|receipt| receipt.contains(finalizer.as_str()));
        if has_cleanup {
            blockers.cleared.push(format!("finalizer cleanup: {finalizer}"));
        } else {
            blockers.unresolved.push(format!("unresolved finalizer: {finalizer}"));
        }
    }
}

fn collect_hold_blockers(input: &DeletionGateInput, blockers: &mut Blockers) {
    for pin_ref in &input.pin_refs {
        blockers.unresolved.push(format!("active pin: {pin_ref}"));
    }
    for retention_ref in &input.retention_policy_refs {
        blockers.unresolved.push(format!("retention hold: {retention_ref}"));
    }
}

fn collect_authority_blockers(input: &DeletionGateInput, blockers: &mut Blockers) {
    if input.deletion_authority_refs.is_empty() {
        blockers.unresolved.push("missing deletion authority evidence".to_string());
        return;
    }
    for auth_ref in &input.deletion_authority_refs {
        blockers.cleared.push(format!("deletion authority: {auth_ref}"));
    }
}

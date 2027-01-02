//! Deletion gate: owner refs, finalizers, pins, retention holds, and deletion authority.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Blockers a deletion gate cleared and those it could not.
struct Blockers {
    cleared: Vec<String>,
    unresolved: Vec<String>,
}

/// Evaluate deletion eligibility from owner refs, finalizers, pins, retention, and authority.
// r[impl molten.lifecycle.gc_cleanup_gates.bounded_facts]
pub fn evaluate_deletion_gate(input: &DeletionGateInput) -> Result<DeletionDecision> {
    validate_deletion_gate_facts(input)?;
    let mut cleared = Vec::with_capacity(
        input
            .owner_refs
            .len()
            .saturating_add(input.finalizers.len())
            .saturating_add(input.deletion_authority_refs.len()),
    );
    let mut unresolved = Vec::with_capacity(
        (input
            .owner_refs
            .len()
            .saturating_add(input.finalizers.len())
            .saturating_add(input.pin_refs.len())
            .saturating_add(input.retention_policy_refs.len()))
        .saturating_add(1),
    );
    for section in [
        collect_owner_blockers(input),
        collect_finalizer_blockers(input),
        collect_hold_blockers(input),
        collect_authority_blockers(input),
    ] {
        cleared.extend(section.cleared);
        unresolved.extend(section.unresolved);
    }
    let is_ready = unresolved.is_empty();
    let decision = if is_ready { "deletion-ready" } else { "blocked" };
    debug_assert_eq!(decision == "deletion-ready", is_ready);
    debug_assert!(is_ready || !unresolved.is_empty());
    Ok(DeletionDecision {
        decision: decision.to_string(),
        diagnostics: if is_ready { cleared.clone() } else { unresolved.clone() },
        cleared_blockers: cleared,
        unresolved_blockers: unresolved,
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
        ensure_count_at_most(subject, count, CountLimit(maximum))?;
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
        return Err(ResourceError::Denied(Denial::DeletionFactTooLarge {
            maximum: MAX_DELETION_FACT_BYTES,
        }));
    }
    debug_assert!(input.owner_refs.len() <= MAX_OWNER_REFS);
    debug_assert!(input.finalizers.len() <= MAX_FINALIZERS);
    Ok(())
}

fn collect_owner_blockers(input: &DeletionGateInput) -> Blockers {
    let mut cleared = Vec::with_capacity(input.owner_refs.len());
    let mut unresolved = Vec::with_capacity(input.owner_refs.len());
    for owner_ref in &input.owner_refs {
        if input.live_owner_refs.contains(&owner_ref.resource_ref) {
            unresolved.push(format!("live owner ref: {} (type: {})", owner_ref.resource_ref, owner_ref.resource_type));
        } else {
            cleared.push(format!("owner ref: {}", owner_ref.resource_ref));
        }
    }
    Blockers { cleared, unresolved }
}

fn collect_finalizer_blockers(input: &DeletionGateInput) -> Blockers {
    let mut cleared = Vec::with_capacity(input.finalizers.len());
    let mut unresolved = Vec::with_capacity(input.finalizers.len());
    for finalizer in &input.finalizers {
        let has_cleanup = input.finalizer_cleanup_receipts.iter().any(|receipt| receipt.contains(finalizer.as_str()));
        if has_cleanup {
            cleared.push(format!("finalizer cleanup: {finalizer}"));
        } else {
            unresolved.push(format!("unresolved finalizer: {finalizer}"));
        }
    }
    Blockers { cleared, unresolved }
}

fn collect_hold_blockers(input: &DeletionGateInput) -> Blockers {
    let unresolved = input
        .pin_refs
        .iter()
        .map(|pin_ref| format!("active pin: {pin_ref}"))
        .chain(input.retention_policy_refs.iter().map(|retention_ref| format!("retention hold: {retention_ref}")))
        .collect();
    Blockers {
        cleared: Vec::new(),
        unresolved,
    }
}

fn collect_authority_blockers(input: &DeletionGateInput) -> Blockers {
    if input.deletion_authority_refs.is_empty() {
        return Blockers {
            cleared: Vec::new(),
            unresolved: vec!["missing deletion authority evidence".to_string()],
        };
    }
    let cleared = input
        .deletion_authority_refs
        .iter()
        .map(|auth_ref| format!("deletion authority: {auth_ref}"))
        .collect();
    Blockers {
        cleared,
        unresolved: Vec::new(),
    }
}

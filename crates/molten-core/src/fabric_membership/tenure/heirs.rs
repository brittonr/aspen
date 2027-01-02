use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// Validate a successor against the exact committed predecessor for one ownership slot.
/// The reference is supplied by the canonical shell; this function performs no hashing or I/O.
/// A predecessor must complete release before its slot can move to another assignment ID;
/// a quarantined predecessor instead uses `validate_quarantined_successor`.
pub fn validate_assignment_successor(
    predecessor: &RoleAssignment,
    predecessor_ref: &str,
    successor: &RoleAssignment,
) -> Vec<AssignmentIssue> {
    let mut issues = validate_successor_binding(predecessor, predecessor_ref, successor);
    if predecessor.state != AssignmentState::Released {
        issues.push(AssignmentIssue::AssignmentNotReleased(predecessor.state));
    }
    issues
}

/// The weakest fence that can exclude a quarantined owner from its successor. The
/// old owner may still run, so a successor on the same node needs a node-local
/// durable fence, and a successor on another node needs a fence both nodes obey
/// (quorum-ordered or externally enforced). A process-local fence never suffices.
pub fn minimum_quarantine_succession_enforcement(
    predecessor: &RoleAssignment,
    successor: &RoleAssignment,
) -> FencingEnforcement {
    if predecessor.node_id == successor.node_id {
        FencingEnforcement::NodeLocalDurable
    } else {
        FencingEnforcement::QuorumOrdered
    }
}

/// The caller's clearance, the owner-persisted reconciliation record, and the independently
/// observed fence that `validate_quarantined_successor` checks a quarantined succession against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuarantineSuccessionEvidence<'a> {
    pub clearance: &'a QuarantineClearance,
    pub reconciliation: Option<&'a QuarantineReconciliation>,
    pub observed_fence: &'a FenceObservation,
}

/// Validate a fenced successor over a `Quarantined` predecessor. Besides the ordinary slot,
/// predecessor, epoch and token binding, the owner-persisted reconciliation record must bind the
/// exact quarantined assignment and match the clearance, and the independently observed fence
/// must already enforce the successor's epoch and token at no less than the derived
/// `minimum_quarantine_succession_enforcement`.
// r[impl molten.fabric_membership.recoverable_pending_and_quarantined_slots]
pub fn validate_quarantined_successor(
    predecessor: &RoleAssignment,
    predecessor_ref: &str,
    successor: &RoleAssignment,
    evidence: &QuarantineSuccessionEvidence<'_>,
) -> Vec<AssignmentIssue> {
    let mut issues = validate_successor_binding(predecessor, predecessor_ref, successor);
    if predecessor.state != AssignmentState::Quarantined {
        issues.push(AssignmentIssue::AssignmentNotQuarantined(predecessor.state));
    }
    if evidence.clearance.quarantined_assignment_ref != predecessor_ref {
        issues.push(AssignmentIssue::QuarantineClearanceMismatch);
    }
    match evidence.reconciliation {
        None => issues.push(AssignmentIssue::QuarantineReconciliationMissing),
        Some(record) => {
            for (field, value) in [
                ("quarantine-reconciliation-ref", record.reconcile_ref.as_str()),
                ("quarantine-reconciliation-basis-ref", record.basis.bound_ref()),
                ("quarantine-reconciliation-evidence-ref", record.evidence_ref.as_str()),
            ] {
                validate_assignment_ref(crate::shared::FieldTag(field), value, &mut issues);
            }
            let is_legacy_mismatch = matches!(
                &record.basis,
                QuarantineReconciliationBasis::LegacyRecord { transition_ref }
                    if predecessor.transition_refs.last() != Some(transition_ref)
            );
            let is_record_matched = record.assignment_id == predecessor.assignment_id
                && record.quarantined_assignment_ref == predecessor_ref
                && record.reconcile_ref == evidence.clearance.reconciliation_ref;
            if !is_record_matched || is_legacy_mismatch {
                issues.push(AssignmentIssue::QuarantineReconciliationMismatch);
            }
        }
    }
    let authority = AssignmentAuthoritySnapshot {
        fencing_profile: evidence.observed_fence.fencing_profile.clone(),
        enforced_assignment_epoch: evidence.observed_fence.enforced_assignment_epoch,
        enforced_fencing_token: evidence.observed_fence.enforced_fencing_token,
        required_enforcement: minimum_quarantine_succession_enforcement(predecessor, successor),
    };
    issues.extend(validate_fencing_profile(&authority.fencing_profile));
    authority_fence_issues(successor, &authority, &mut issues);
    debug_assert!(!issues.is_empty() || predecessor.state == AssignmentState::Quarantined);
    debug_assert!(!issues.is_empty() || evidence.reconciliation.is_some());
    issues
}

fn validate_successor_binding(
    predecessor: &RoleAssignment,
    predecessor_ref: &str,
    successor: &RoleAssignment,
) -> Vec<AssignmentIssue> {
    let mut issues = validate_assignment(predecessor);
    issues.extend(validate_assignment(successor));
    let is_same_slot = predecessor.extension_id == successor.extension_id
        && predecessor.service_id == successor.service_id
        && predecessor.role_id == successor.role_id;
    if !is_same_slot || predecessor.assignment_id == successor.assignment_id {
        issues.push(AssignmentIssue::RoleOwnershipMismatch);
    }
    if successor.predecessor_assignment_ref.as_deref() != Some(predecessor_ref)
        || successor.predecessor_epoch != Some(predecessor.assignment_epoch)
    {
        issues.push(AssignmentIssue::PredecessorAssignmentMismatch);
    }
    if successor.service_generation < predecessor.service_generation {
        issues.push(AssignmentIssue::StaleServiceGeneration {
            expected: predecessor.service_generation,
            actual: successor.service_generation,
        });
    }
    if successor.assignment_epoch <= predecessor.assignment_epoch {
        issues.push(AssignmentIssue::SuccessorEpochNotAdvanced);
    }
    if successor.fencing_token <= predecessor.fencing_token {
        issues.push(AssignmentIssue::StaleFencingToken {
            expected: predecessor.fencing_token,
            actual: successor.fencing_token,
        });
    }
    debug_assert!(!issues.is_empty() || successor.assignment_epoch > predecessor.assignment_epoch);
    debug_assert!(!issues.is_empty() || successor.fencing_token > predecessor.fencing_token);
    issues
}

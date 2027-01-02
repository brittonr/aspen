use super::*;

pub(super) fn role_key(assignment: &crate::RoleAssignment) -> molten_transport_fabric::fabric::BoundaryResult<String> {
    molten_preserves_shell::canonical_hash(&molten_preserves_shell::record("fabric-assignment-role-slot-v1", vec![
        molten_preserves_shell::string(&assignment.extension_id),
        molten_preserves_shell::string(&assignment.service_id),
        molten_preserves_shell::string(&assignment.role_id),
    ]))
    .map_err(molten_transport_fabric::fabric::BoundaryError::from)
}

pub(super) fn require_role(
    owner: Option<&str>,
    assignment: &crate::RoleAssignment,
) -> molten_transport_fabric::fabric::BoundaryResult<()> {
    if owner != Some(assignment.assignment_id.as_str()) {
        return Err(molten_transport_fabric::fabric::BoundaryError::storage(
            "assignment is not the current owner of its role slot",
        ));
    }
    Ok(())
}

/// A quarantine succession request together with the fence observed from the fencing authority.
pub(super) struct QuarantineAdmission<'a> {
    pub(super) clearance: &'a crate::QuarantineClearance,
    pub(super) fence: crate::FenceObservation,
}

/// Observes, from the fencing authority, the fence enforced for the proposed successor.
pub(super) fn observe_successor_fence(
    proposal: &crate::AssignmentProposal,
    fencing: &mut dyn crate::FencingAuthorityPort,
) -> molten_transport_fabric::fabric::BoundaryResult<crate::FenceObservation> {
    let successor = crate::propose_assignment(proposal).map_err(|issues| {
        molten_transport_fabric::fabric::BoundaryError::malformed(format!("invalid proposal: {issues:?}"))
    })?;
    fencing.observe_fence(&successor)
}

pub(super) fn admit_initialization(
    predecessor: Option<&crate::CurrentAssignment>,
    assignment: &crate::RoleAssignment,
    quarantine: Option<QuarantineAdmission<'_>>,
    reconciliation: Option<&crate::QuarantineReconciliation>,
) -> molten_transport_fabric::fabric::BoundaryResult<()> {
    let issues = match (predecessor, quarantine) {
        (Some(predecessor), None) => {
            crate::validate_assignment_successor(&predecessor.assignment, &predecessor.assignment_ref, assignment)
        }
        (Some(predecessor), Some(quarantine)) => crate::validate_quarantined_successor(
            &predecessor.assignment,
            &predecessor.assignment_ref,
            assignment,
            &crate::QuarantineSuccessionEvidence {
                clearance: quarantine.clearance,
                reconciliation,
                observed_fence: &quarantine.fence,
            },
        ),
        (None, Some(_)) => {
            return Err(molten_transport_fabric::fabric::BoundaryError::storage(
                "quarantine successor requires a quarantined role-slot owner",
            ));
        }
        (None, None) => {
            if assignment.predecessor_assignment_ref.is_some() || assignment.predecessor_epoch.is_some() {
                return Err(molten_transport_fabric::fabric::BoundaryError::storage(
                    "initial role assignment cannot name an absent predecessor",
                ));
            }
            Vec::new()
        }
    };
    if !issues.is_empty() {
        return Err(molten_transport_fabric::fabric::BoundaryError::storage(format!(
            "assignment successor denied: {issues:?}"
        )));
    }
    debug_assert!(issues.is_empty());
    debug_assert!(!assignment.assignment_id.is_empty());
    Ok(())
}

pub(super) fn require_key(
    record: &codec::AssignmentRecord,
    assignment_id: &str,
) -> molten_transport_fabric::fabric::BoundaryResult<()> {
    if record.assignment.assignment_id != assignment_id {
        return Err(molten_transport_fabric::fabric::BoundaryError::malformed(
            "stored assignment does not match its key",
        ));
    }
    Ok(())
}

pub(super) fn storage_error(error: impl std::fmt::Display) -> molten_transport_fabric::fabric::BoundaryError {
    molten_transport_fabric::fabric::BoundaryError::storage(format!("assignment store: {error}"))
}

pub(super) fn uncertain_error(error: impl std::fmt::Display) -> molten_transport_fabric::fabric::BoundaryError {
    molten_transport_fabric::fabric::BoundaryError::uncertain(format!("assignment store outcome uncertain: {error}"))
}

// Quarantine reconciliation records and the evidence and authorization they bind.

use super::*;

/// The port's evidence names exactly this intent: assignment, command transition, kind and ref.
pub(super) fn evidence_binds(
    evidence: &crate::RoleIntentEvidence,
    transition: &crate::AssignmentTransition,
    intent_ref: &str,
) -> bool {
    evidence.assignment_id == transition.next.assignment_id
        && transition.next.transition_refs.last() == Some(&evidence.transition_ref)
        && evidence.kind == transition.kind
        && evidence.intent_ref == intent_ref
        && valid_ref(&evidence.evidence_ref)
}

/// Asks the quarantine authority to authorize one exact recovery of `committed` and verifies the
/// decision echoes that request.
pub(super) fn authorize(
    authority: &mut dyn crate::QuarantineAuthorityPort,
    committed: &crate::RoleAssignment,
    basis: crate::QuarantineReconciliationBasis,
) -> molten_transport_fabric::fabric::BoundaryResult<String> {
    let request = crate::QuarantineAuthorizationRequest {
        assignment_id: committed.assignment_id.clone(),
        committed_assignment_ref: molten_preserves_shell::canonical_hash(&assignment_value(committed))
            .map_err(molten_transport_fabric::fabric::BoundaryError::from)?,
        basis,
    };
    let authorization = authority.authorize_quarantine(&request)?;
    if authorization.request != request || !valid_ref(&authorization.authorization_ref) {
        return Err(molten_transport_fabric::fabric::BoundaryError::malformed(
            "quarantine authorization does not bind the exact recovery request",
        ));
    }
    Ok(authorization.authorization_ref)
}

/// The quarantine transition ref is derived from the intent it resolves, never caller-chosen.
pub(super) fn quarantine_transition_ref(intent_ref: &str) -> molten_transport_fabric::fabric::BoundaryResult<String> {
    molten_preserves_shell::canonical_hash(&molten_preserves_shell::record(
        "fabric-assignment-quarantine-reconcile-transition-v1",
        vec![molten_preserves_shell::string(intent_ref)],
    ))
    .map_err(molten_transport_fabric::fabric::BoundaryError::from)
}

const QUARANTINE_RECONCILIATION_RECORD: &str = "fabric-assignment-quarantine-reconciliation-v1";

pub(super) fn quarantine_reconciliation(
    quarantined: &crate::RoleAssignment,
    basis: crate::QuarantineReconciliationBasis,
    evidence_ref: &str,
) -> molten_transport_fabric::fabric::BoundaryResult<(crate::QuarantineReconciliation, Vec<u8>)> {
    let quarantined_assignment_ref = molten_preserves_shell::canonical_hash(&assignment_value(quarantined))
        .map_err(molten_transport_fabric::fabric::BoundaryError::from)?;
    reconciliation_from_fields(
        ReconciliationFields {
            assignment_id: &quarantined.assignment_id,
            quarantined_assignment_ref: &quarantined_assignment_ref,
            evidence_ref,
        },
        basis,
    )
}

struct ReconciliationFields<'a> {
    assignment_id: &'a str,
    quarantined_assignment_ref: &'a str,
    evidence_ref: &'a str,
}

fn reconciliation_from_fields(
    fields: ReconciliationFields<'_>,
    basis: crate::QuarantineReconciliationBasis,
) -> molten_transport_fabric::fabric::BoundaryResult<(crate::QuarantineReconciliation, Vec<u8>)> {
    let value = molten_preserves_shell::record(QUARANTINE_RECONCILIATION_RECORD, vec![
        molten_preserves_shell::string(fields.assignment_id),
        molten_preserves_shell::string(fields.quarantined_assignment_ref),
        molten_preserves_shell::string(basis.label()),
        molten_preserves_shell::string(basis.bound_ref()),
        molten_preserves_shell::string(fields.evidence_ref),
    ]);
    let reconcile_ref =
        molten_preserves_shell::canonical_hash(&value).map_err(molten_transport_fabric::fabric::BoundaryError::from)?;
    let bytes = molten_preserves_shell::canonical_bytes(&value)
        .map_err(molten_transport_fabric::fabric::BoundaryError::from)?;
    debug_assert!(!reconcile_ref.is_empty());
    debug_assert!(!bytes.is_empty());
    Ok((
        crate::QuarantineReconciliation {
            assignment_id: fields.assignment_id.to_string(),
            quarantined_assignment_ref: fields.quarantined_assignment_ref.to_string(),
            basis,
            evidence_ref: fields.evidence_ref.to_string(),
            reconcile_ref,
        },
        bytes,
    ))
}

fn reconciliation_basis(
    label: &str,
    bound_ref: String,
) -> molten_transport_fabric::fabric::BoundaryResult<crate::QuarantineReconciliationBasis> {
    match label {
        "committed-effect" => Ok(crate::QuarantineReconciliationBasis::CommittedEffect { intent_ref: bound_ref }),
        "reconciled-intent" => Ok(crate::QuarantineReconciliationBasis::ReconciledIntent { intent_ref: bound_ref }),
        "legacy-record" => Ok(crate::QuarantineReconciliationBasis::LegacyRecord {
            transition_ref: bound_ref,
        }),
        _ => Err(invalid("unknown quarantine reconciliation basis")),
    }
}

/// Decodes a stored reconciliation record and recomputes its identity; the record must belong to
/// `assignment_id` and re-encode to exactly the stored bytes.
pub(in super::super) fn decode_reconciliation(
    bytes: &[u8],
    assignment_id: &str,
) -> molten_transport_fabric::fabric::BoundaryResult<crate::QuarantineReconciliation> {
    if bytes.len() > MAX_RECORD_BYTES {
        return Err(invalid("reconciliation record exceeds 4 MiB bound"));
    }
    let value = molten_preserves_shell::parse_canonical_bytes(bytes)
        .map_err(molten_transport_fabric::fabric::BoundaryError::from)?;
    let values = fields(&value, QUARANTINE_RECONCILIATION_RECORD, 5)?;
    let basis = reconciliation_basis(&text(&values[2])?, text(&values[3])?)?;
    let (record, canonical) = reconciliation_from_fields(
        ReconciliationFields {
            assignment_id: &text(&values[0])?,
            quarantined_assignment_ref: &text(&values[1])?,
            evidence_ref: &text(&values[4])?,
        },
        basis,
    )?;
    if record.assignment_id != assignment_id || canonical != bytes {
        return Err(invalid("stored quarantine reconciliation does not match its key"));
    }
    debug_assert_eq!(record.assignment_id, assignment_id);
    debug_assert_eq!(canonical, bytes);
    Ok(record)
}

use super::*;

pub(super) fn assignment_value(assignment: &crate::RoleAssignment) -> Value {
    molten_preserves_shell::record(ASSIGNMENT_RECORD, vec![
        molten_preserves_shell::string(&assignment.schema),
        molten_preserves_shell::string(&assignment.assignment_id),
        molten_preserves_shell::string(&assignment.extension_id),
        molten_preserves_shell::string(&assignment.service_id),
        molten_preserves_shell::string(&assignment.role_id),
        molten_preserves_shell::string(&assignment.role_kind),
        molten_preserves_shell::string(&assignment.node_id),
        molten_preserves_shell::u64_value(assignment.service_generation),
        molten_preserves_shell::u64_value(assignment.assignment_epoch),
        molten_preserves_shell::u64_value(assignment.fencing_token),
        molten_preserves_shell::string(&assignment.fencing_profile_ref),
        molten_preserves_shell::string(&assignment.resource_reservation_ref),
        molten_preserves_shell::string(&assignment.placement_plan_ref),
        molten_preserves_shell::string(&assignment.authority_ref),
        optional_text(assignment.durable_state_ref.as_deref()),
        optional_text(assignment.predecessor_assignment_ref.as_deref()),
        molten_preserves_shell::sequence(
            assignment.predecessor_epoch.into_iter().map(molten_preserves_shell::u64_value).collect(),
        ),
        molten_preserves_shell::string(assignment.state.as_str()),
        molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(assignment.uncertain_old_owner)),
        molten_preserves_shell::sequence(
            assignment.transition_refs.iter().map(molten_preserves_shell::string).collect(),
        ),
    ])
}

fn decode_assignment(value: &Value) -> molten_transport_fabric::fabric::BoundaryResult<crate::RoleAssignment> {
    let values = fields(value, ASSIGNMENT_RECORD, 20)?;
    let predecessor = items(&values[16], 1)?;
    let transitions = items(&values[19], crate::MAX_MEMBERSHIP_ITEMS)?;
    let assignment = crate::RoleAssignment {
        schema: text(&values[0])?,
        assignment_id: text(&values[1])?,
        extension_id: text(&values[2])?,
        service_id: text(&values[3])?,
        role_id: text(&values[4])?,
        role_kind: text(&values[5])?,
        node_id: text(&values[6])?,
        service_generation: integer(&values[7])?,
        assignment_epoch: integer(&values[8])?,
        fencing_token: integer(&values[9])?,
        fencing_profile_ref: text(&values[10])?,
        resource_reservation_ref: text(&values[11])?,
        placement_plan_ref: text(&values[12])?,
        authority_ref: text(&values[13])?,
        durable_state_ref: decode_optional_text(&values[14])?,
        predecessor_assignment_ref: decode_optional_text(&values[15])?,
        predecessor_epoch: predecessor.first().map(integer).transpose()?,
        state: state(&text(&values[17])?)?,
        uncertain_old_owner: values[18].as_boolean().ok_or_else(|| invalid("expected assignment boolean"))?,
        transition_refs: transitions
            .iter()
            .map(text)
            .collect::<molten_transport_fabric::fabric::BoundaryResult<_>>()?,
    };
    let issues = crate::validate_assignment(&assignment);
    if !issues.is_empty() {
        return Err(invalid(format!("invalid stored assignment: {issues:?}")));
    }
    debug_assert_eq!(values.len(), 20);
    debug_assert!(issues.is_empty());
    Ok(assignment)
}

pub(super) fn fields(
    value: &Value,
    label: &str,
    count: usize,
) -> molten_transport_fabric::fabric::BoundaryResult<Vec<Value>> {
    let values = value
        .collect_simple_record(label, Some(count))
        .ok_or_else(|| invalid(format!("expected {label}")))?;
    Ok(values.fields_iter().map(molten_preserves_shell::value_to_iovalue).collect())
}

fn items(value: &Value, maximum: usize) -> molten_transport_fabric::fabric::BoundaryResult<Vec<Value>> {
    let values = value.collect_sequence().ok_or_else(|| invalid("expected assignment sequence"))?;
    if values.len() > maximum {
        return Err(invalid("assignment sequence exceeds bound"));
    }
    Ok(values.iter().map(molten_preserves_shell::value_to_iovalue).collect())
}

pub(super) fn text(value: &Value) -> molten_transport_fabric::fabric::BoundaryResult<String> {
    value
        .as_string()
        .map(|value| value.to_string())
        .ok_or_else(|| invalid("expected assignment string"))
}

fn integer(value: &Value) -> molten_transport_fabric::fabric::BoundaryResult<u64> {
    value
        .as_u64()
        .ok_or_else(|| invalid("expected assignment integer"))?
        .map_err(|_| invalid("assignment integer out of range"))
}

fn optional_text(value: Option<&str>) -> Value {
    molten_preserves_shell::sequence(value.into_iter().map(molten_preserves_shell::string).collect())
}

fn decode_optional_text(value: &Value) -> molten_transport_fabric::fabric::BoundaryResult<Option<String>> {
    items(value, 1)?.first().map(text).transpose()
}

fn state(value: &str) -> molten_transport_fabric::fabric::BoundaryResult<crate::AssignmentState> {
    [
        crate::AssignmentState::Proposed,
        crate::AssignmentState::Reserved,
        crate::AssignmentState::Assigned,
        crate::AssignmentState::Acknowledged,
        crate::AssignmentState::Active,
        crate::AssignmentState::Draining,
        crate::AssignmentState::Replacing,
        crate::AssignmentState::Released,
        crate::AssignmentState::Failed,
        crate::AssignmentState::Quarantined,
    ]
    .into_iter()
    .find(|state| state.as_str() == value)
    .ok_or_else(|| invalid("unknown assignment state"))
}

fn command_kind(value: &str) -> molten_transport_fabric::fabric::BoundaryResult<crate::AssignmentCommandKind> {
    [
        crate::AssignmentCommandKind::Reserve,
        crate::AssignmentCommandKind::Assign,
        crate::AssignmentCommandKind::Acknowledge,
        crate::AssignmentCommandKind::Activate,
        crate::AssignmentCommandKind::BeginDrain,
        crate::AssignmentCommandKind::BeginReplacement,
        crate::AssignmentCommandKind::Release,
        crate::AssignmentCommandKind::Fail,
        crate::AssignmentCommandKind::Quarantine,
    ]
    .into_iter()
    .find(|kind| kind.as_str() == value)
    .ok_or_else(|| invalid("unknown assignment command"))
}

pub(super) fn valid_ref(value: &str) -> bool {
    value.strip_prefix("blake3:").is_some_and(|hex| {
        hex.len() == 64 && hex.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    })
}

pub(super) fn invalid(message: impl Into<String>) -> molten_transport_fabric::fabric::BoundaryError {
    molten_transport_fabric::fabric::BoundaryError::malformed(message)
}

pub(super) fn validate_transition(
    current: &crate::RoleAssignment,
    transition: &crate::AssignmentTransition,
) -> molten_transport_fabric::fabric::BoundaryResult<()> {
    let next = &transition.next;
    let transition_ref = next.transition_refs.last().ok_or_else(|| invalid("transition lacks command reference"))?;
    let command = crate::AssignmentCommand {
        kind: transition.kind,
        assignment_id: next.assignment_id.clone(),
        service_generation: next.service_generation,
        assignment_epoch: next.assignment_epoch,
        fencing_token: next.fencing_token,
        transition_ref: transition_ref.clone(),
        uncertain_old_owner: next.uncertain_old_owner && !current.uncertain_old_owner,
    };
    let expected = crate::apply_assignment_command(current, &command)
        .map_err(|issues| invalid(format!("invalid assignment transition: {issues:?}")))?;
    if &expected != transition {
        return Err(invalid("transition differs from pure assignment command"));
    }
    Ok(())
}

pub(super) fn intent_reference(
    current: &crate::RoleAssignment,
    transition: &crate::AssignmentTransition,
) -> molten_transport_fabric::fabric::BoundaryResult<String> {
    molten_preserves_shell::canonical_hash(&molten_preserves_shell::record("fabric-assignment-owner-intent-v1", vec![
        assignment_value(current),
        molten_preserves_shell::string(transition.kind.as_str()),
        assignment_value(&transition.next),
    ]))
    .map_err(molten_transport_fabric::fabric::BoundaryError::from)
}

pub(in super::super) fn encode_record(
    state: &AssignmentRecord,
) -> molten_transport_fabric::fabric::BoundaryResult<Vec<u8>> {
    encode_state(
        &state.assignment,
        state.pending.as_ref().map(|(transition, reference)| (transition, reference.as_str())),
    )
}

pub(super) fn encode_state(
    assignment: &crate::RoleAssignment,
    pending: Option<(&crate::AssignmentTransition, &str)>,
) -> molten_transport_fabric::fabric::BoundaryResult<Vec<u8>> {
    let pending = pending.map(|(transition, intent_ref)| {
        molten_preserves_shell::record("pending-assignment-intent-v1", vec![
            molten_preserves_shell::string(transition.kind.as_str()),
            assignment_value(&transition.next),
            molten_preserves_shell::string(intent_ref),
        ])
    });
    let value = molten_preserves_shell::record("fabric-assignment-owner-state-v1", vec![
        assignment_value(assignment),
        molten_preserves_shell::sequence(pending.into_iter().collect()),
    ]);
    let bytes = molten_preserves_shell::canonical_bytes(&value)
        .map_err(molten_transport_fabric::fabric::BoundaryError::from)?;
    if bytes.len() > MAX_RECORD_BYTES {
        return Err(invalid("assignment record exceeds 4 MiB bound"));
    }
    Ok(bytes)
}

pub(in super::super) fn decode_record(
    bytes: &[u8],
) -> molten_transport_fabric::fabric::BoundaryResult<AssignmentRecord> {
    if bytes.len() > MAX_RECORD_BYTES {
        return Err(invalid("assignment record exceeds 4 MiB bound"));
    }
    let value = molten_preserves_shell::parse_canonical_bytes(bytes)
        .map_err(molten_transport_fabric::fabric::BoundaryError::from)?;
    let values = fields(&value, "fabric-assignment-owner-state-v1", 2)?;
    let assignment = decode_assignment(&values[0])?;
    let pending = items(&values[1], 1)?;
    let pending = pending
        .first()
        .map(|value| {
            let fields = fields(value, "pending-assignment-intent-v1", 3)?;
            let kind = command_kind(&text(&fields[0])?)?;
            let next = decode_assignment(&fields[1])?;
            let transition = crate::AssignmentTransition {
                previous_state: assignment.state,
                next,
                kind,
            };
            validate_transition(&assignment, &transition)?;
            let intent_ref = text(&fields[2])?;
            if intent_reference(&assignment, &transition)? != intent_ref {
                return Err(invalid("stored pending intent identity mismatch"));
            }
            Ok((transition, intent_ref))
        })
        .transpose()?;
    debug_assert!(bytes.len() <= MAX_RECORD_BYTES);
    debug_assert_eq!(values.len(), 2);
    Ok(AssignmentRecord { assignment, pending })
}

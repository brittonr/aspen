//! Projected endpoints and their endpoint-local states as canonical values.

use super::super::wire::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

type Value = molten_preserves_core::model::PackedValue;
type ProtocolError = crate::denial::ProtocolError;
type Result<T, E = ProtocolError> = crate::denial::Result<T, E>;
type ProtocolEndpoint = super::super::kinds::ProtocolEndpoint;
type ProtocolLocalAction = crate::choreography::endpoint::ProtocolLocalAction;
type ProtocolLocalBranch = crate::choreography::endpoint::ProtocolLocalBranch;
type ProtocolLocalState = crate::choreography::endpoint::ProtocolLocalState;
type ProtocolLocalTerminal = crate::choreography::endpoint::ProtocolLocalTerminal;

const PROTOCOL_ENDPOINT_SCHEMA: &str = molten_preserves_core::schema::PROTOCOL_ENDPOINT_SCHEMA;
const PROTOCOL_LOCAL_STATE_SCHEMA: &str = molten_preserves_core::schema::PROTOCOL_LOCAL_STATE_SCHEMA;
const MAX_PROTOCOL_ITEMS: usize = crate::rules::MAX_PROTOCOL_ITEMS;
const MAX_PROTOCOL_STEPS: usize = crate::rules::MAX_PROTOCOL_STEPS;

pub(crate) fn protocol_endpoint(
    manifest: &super::super::kinds::ProtocolManifest,
    role: &crate::manifest::RegistryEntry,
    local_state: ProtocolLocalState,
) -> Result<ProtocolEndpoint> {
    let local_value = protocol_local_state_value(&local_state)?;
    let endpoint_value = record("protocol-endpoint-v1", vec![
        string(PROTOCOL_ENDPOINT_SCHEMA),
        record("protocol", vec![string(&manifest.manifest_ref)]),
        record("role", vec![string(&role.name)]),
        record("role-id", vec![u64_value(u64::from(role.id))]),
        record("state", vec![local_value]),
        checks_value(&["canonical-protocol-endpoint", "trellis-projection", "transport-neutral"]),
    ]);
    parse_protocol_endpoint(&endpoint_value)
}

pub fn parse_protocol_endpoint(value: &Value) -> Result<ProtocolEndpoint> {
    let fields = simple_record(value, "protocol-endpoint-v1", 6, "expected <protocol-endpoint-v1 ...>")?;
    require_schema(&fields[0], PROTOCOL_ENDPOINT_SCHEMA, "protocol endpoint schema")?;
    let protocol_ref = record_ref(&fields[1], "protocol")?;
    let role = record_string(&fields[2], "role")?;
    let role_id = u32::try_from(record_u64(&fields[3], "role-id")?)
        .map_err(|error| ProtocolError::artifact(format!("protocol role id out of range: {error}")))?;
    let local_value = record_value(&fields[4], "state")?;
    let local_state = parse_protocol_local_state(&local_value)?;
    Ok(ProtocolEndpoint {
        endpoint_ref: canonical_hash(value),
        protocol_ref,
        role,
        role_id,
        local_state,
        value: value.clone(),
    })
}

pub fn protocol_local_state_value(state: &ProtocolLocalState) -> Result<Value> {
    crate::rules::ensure_count_at_most(state.actions.len(), MAX_PROTOCOL_STEPS, "protocol local actions")?;
    let mut actions = Vec::with_capacity(state.actions.len());
    for action in &state.actions {
        actions.push(local_action_value(action)?);
    }
    Ok(record("protocol-local-state-v1", vec![
        string(PROTOCOL_LOCAL_STATE_SCHEMA),
        record("actions", vec![sequence(actions)]),
        record("terminal", vec![local_terminal_value(&state.terminal)?]),
        checks_value(&["canonical-protocol-local-state", "bounded-projection"]),
    ]))
}

pub fn parse_protocol_local_state(value: &Value) -> Result<ProtocolLocalState> {
    let fields = simple_record(value, "protocol-local-state-v1", 4, "expected <protocol-local-state-v1 ...>")?;
    require_schema(&fields[0], PROTOCOL_LOCAL_STATE_SCHEMA, "protocol local state schema")?;
    Ok(ProtocolLocalState {
        actions: parse_local_actions(&fields[1])?,
        terminal: parse_local_terminal(&fields[2])?,
    })
}

fn local_action_value(action: &ProtocolLocalAction) -> Result<Value> {
    crate::rules::validate_direction(&action.direction)?;
    crate::rules::validate_name(&action.peer, "protocol local action peer")?;
    crate::rules::validate_name(&action.label, "protocol local action label")?;
    crate::rules::validate_name(&action.payload_tag, "protocol local action payload")?;
    let record_label = if action.direction == "send" { "send" } else { "recv" };
    Ok(record(record_label, vec![string(&action.peer), string(&action.label), string(&action.payload_tag)]))
}

fn local_terminal_value(terminal: &ProtocolLocalTerminal) -> Result<Value> {
    match terminal {
        ProtocolLocalTerminal::End => Ok(record("end", Vec::new())),
        ProtocolLocalTerminal::InternalChoice(branches) => {
            Ok(record("internal-choice", vec![local_branch_sequence(branches)?]))
        }
        ProtocolLocalTerminal::Offer { from_role, branches } => Ok(record("offer", vec![
            record("from", vec![string(from_role)]),
            record("branches", vec![local_branch_sequence(branches)?]),
        ])),
    }
}

fn local_branch_sequence(branches: &[ProtocolLocalBranch]) -> Result<Value> {
    crate::rules::ensure_count_at_most(branches.len(), MAX_PROTOCOL_ITEMS, "protocol local branches")?;
    let mut values = Vec::with_capacity(branches.len());
    for branch in branches {
        let mut actions = Vec::with_capacity(branch.actions.len());
        for action in &branch.actions {
            actions.push(local_action_value(action)?);
        }
        values.push(record("branch", vec![string(&branch.label), sequence(actions)]));
    }
    Ok(sequence(values))
}

fn parse_local_actions(value: &Value) -> Result<Vec<ProtocolLocalAction>> {
    let fields = simple_record(value, "actions", 1, "expected protocol local actions")?;
    parse_local_action_sequence(&fields[0])
}

fn parse_local_action_sequence(value: &Value) -> Result<Vec<ProtocolLocalAction>> {
    let values =
        as_sequence(value).ok_or_else(|| ProtocolError::artifact("expected protocol local action sequence"))?;
    crate::rules::ensure_count_at_most(values.len(), MAX_PROTOCOL_STEPS, "protocol local actions")?;
    values.iter().map(parse_local_action).collect()
}

fn parse_local_action(value: &Value) -> Result<ProtocolLocalAction> {
    let (direction, fields) = match value.symbol_record_fields("send", 3) {
        Some(fields) => ("send", fields),
        None => ("recv", simple_record(value, "recv", 3, "expected protocol local send or recv")?),
    };
    Ok(ProtocolLocalAction {
        direction: direction.to_string(),
        peer: required_string(&fields[0], &format!("{direction} peer"))?,
        label: required_string(&fields[1], &format!("{direction} label"))?,
        payload_tag: required_string(&fields[2], &format!("{direction} payload"))?,
    })
}

fn parse_local_terminal(value: &Value) -> Result<ProtocolLocalTerminal> {
    let fields = simple_record(value, "terminal", 1, "expected protocol local terminal")?;
    if is_record(&fields[0], "end", 0) {
        return Ok(ProtocolLocalTerminal::End);
    }
    if let Some(choice) = fields[0].symbol_record_fields("internal-choice", 1) {
        return Ok(ProtocolLocalTerminal::InternalChoice(parse_local_branches(&choice[0])?));
    }
    let offer = simple_record(&fields[0], "offer", 2, "expected protocol local terminal value")?;
    Ok(ProtocolLocalTerminal::Offer {
        from_role: record_string(&offer[0], "from")?,
        branches: parse_local_branches_record(&offer[1])?,
    })
}

fn parse_local_branches_record(value: &Value) -> Result<Vec<ProtocolLocalBranch>> {
    let fields = simple_record(value, "branches", 1, "expected protocol local branch record")?;
    parse_local_branches(&fields[0])
}

fn parse_local_branches(value: &Value) -> Result<Vec<ProtocolLocalBranch>> {
    let values =
        as_sequence(value).ok_or_else(|| ProtocolError::artifact("expected protocol local branch sequence"))?;
    crate::rules::ensure_count_at_most(values.len(), MAX_PROTOCOL_ITEMS, "protocol local branches")?;
    let mut branches = Vec::with_capacity(values.len());
    for branch in values {
        let fields = simple_record(branch, "branch", 2, "expected protocol local branch")?;
        branches.push(ProtocolLocalBranch {
            label: required_string(&fields[0], "protocol local branch label")?,
            actions: parse_local_action_sequence(&fields[1])?,
        });
    }
    Ok(branches)
}

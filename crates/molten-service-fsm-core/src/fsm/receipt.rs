//! The canonical transition receipt and state identity values.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) struct TransitionValueInput<'a> {
    pub(super) state: &'a State,
    pub(super) event: &'a Event,
    pub(super) next: &'a State,
    pub(super) decision: &'a str,
    pub(super) shell_intents: &'a [String],
    pub(super) diagnostics: &'a [String],
}

/// `<node-control-service-fsm-transition-v1 ...>`.
pub(super) fn transition_value(input: TransitionValueInput<'_>) -> Result<PackedValue> {
    let TransitionValueInput {
        state,
        event,
        next,
        decision,
        shell_intents,
        diagnostics,
    } = input;
    let label = molten_preserves_core::view::FieldLabel;
    debug_assert!(matches!(decision, DECISION_PASS | DECISION_DENY));
    debug_assert!(!state.state_ref.is_empty());
    Ok(record("node-control-service-fsm-transition-v1", vec![
        string(SERVICE_FSM_SCHEMA),
        field_string(label("decision"), decision),
        field_string(label("event"), &event.event_name),
        field_string(label("prior-state"), &state.state_ref),
        field_string(label("prior-state-name"), &state.state_name),
        field_string(label("next-state"), &next.state_ref),
        field_string(label("next-state-name"), &next.state_name),
        field_string(label("startup"), event.startup_ref.as_deref().unwrap_or("none")),
        field_string(label("service-lock"), event.service_lock_ref.as_deref().unwrap_or("none")),
        field_string(label("supervisor-policy"), event.supervisor_policy_ref.as_deref().unwrap_or("none")),
        field_sequence("authority", ref_values(&event.authority_refs)?),
        field_sequence("policy", ref_values(&event.policy_refs)?),
        field_sequence("resource", ref_values(&event.resource_refs)?),
        field_sequence("shell-intents", string_values(shell_intents)?),
        field_sequence("diagnostics", string_values(diagnostics)?),
        field_sequence(
            "caveats",
            string_values(&[
                "service locks are lifecycle evidence only and do not grant operation authority".to_string(),
            ])?,
        ),
    ]))
}

pub(super) struct StateRefInput<'a> {
    pub(super) state_name: &'a str,
    pub(super) startup_ref: Option<&'a str>,
    pub(super) service_lock_ref: Option<&'a str>,
    pub(super) heartbeat_count: u64,
    pub(super) restart_count: u64,
}

/// The `blake3:` identity of `<node-control-service-fsm-state-v1 ...>`.
pub(super) fn state_ref(input: StateRefInput<'_>) -> String {
    let label = molten_preserves_core::view::FieldLabel;
    let value = record("node-control-service-fsm-state-v1", vec![
        field_string(label("state"), input.state_name),
        field_string(label("startup"), input.startup_ref.unwrap_or("none")),
        field_string(label("service-lock"), input.service_lock_ref.unwrap_or("none")),
        field_string(label("heartbeat-count"), &input.heartbeat_count.to_string()),
        field_string(label("restart-count"), &input.restart_count.to_string()),
    ]);
    canonical_hash(&value)
}

fn field_string(label: molten_preserves_core::view::FieldLabel<'_>, value: &str) -> PackedValue {
    record(label.as_str(), vec![string(value)])
}

fn field_sequence(label: &str, values: Vec<PackedValue>) -> PackedValue {
    record(label, vec![sequence(values)])
}

fn ref_values(refs: &[String]) -> Result<Vec<PackedValue>> {
    validate_refs(refs, "service FSM ref")?;
    Ok(refs.iter().map(string).collect())
}

fn string_values(values: &[String]) -> Result<Vec<PackedValue>> {
    ensure_count_at_most(values.len(), MAX_DIAGNOSTICS, "service FSM string values")?;
    Ok(values.iter().map(string).collect())
}

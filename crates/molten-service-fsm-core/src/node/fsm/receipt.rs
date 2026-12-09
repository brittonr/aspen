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
    Ok(record("node-control-service-fsm-transition-v1", vec![
        string(SERVICE_FSM_SCHEMA),
        field_string("decision", decision),
        field_string("event", &event.event_name),
        field_string("prior-state", &state.state_ref),
        field_string("prior-state-name", &state.state_name),
        field_string("next-state", &next.state_ref),
        field_string("next-state-name", &next.state_name),
        field_string("startup", event.startup_ref.as_deref().unwrap_or("none")),
        field_string("service-lock", event.service_lock_ref.as_deref().unwrap_or("none")),
        field_string("supervisor-policy", event.supervisor_policy_ref.as_deref().unwrap_or("none")),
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

/// The `blake3:` identity of `<node-control-service-fsm-state-v1 ...>`.
pub(super) fn state_ref(
    state_name: &str,
    startup_ref: Option<&str>,
    service_lock_ref: Option<&str>,
    heartbeat_count: u64,
    restart_count: u64,
) -> String {
    let value = record("node-control-service-fsm-state-v1", vec![
        field_string("state", state_name),
        field_string("startup", startup_ref.unwrap_or("none")),
        field_string("service-lock", service_lock_ref.unwrap_or("none")),
        field_string("heartbeat-count", &heartbeat_count.to_string()),
        field_string("restart-count", &restart_count.to_string()),
    ]);
    canonical_hash(&value)
}

fn field_string(label: &str, value: &str) -> PackedValue {
    record(label, vec![string(value)])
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

//! Shape checks on states and events: known names, canonical refs and bounded ref lists.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const STATE_NAMES: &[&str] = &[
    STATE_UNINITIALIZED,
    STATE_INITIALIZED,
    STATE_STARTUP_LOCKED,
    STATE_SERVICE_LOCK_HELD,
    STATE_SERVING,
    STATE_DRAINING,
    STATE_STOPPED,
    STATE_STALE_LOCK_RECOVERY_PENDING,
    STATE_STALE_LOCK_RECOVERED,
    STATE_FAILED,
];

const EVENT_NAMES: &[&str] = &[
    EVENT_INIT,
    EVENT_STARTUP,
    EVENT_ACQUIRE_SERVICE_LOCK,
    EVENT_SERVE,
    EVENT_HEARTBEAT,
    EVENT_DUPLICATE_RUNNER,
    EVENT_STALE_LOCK_DETECTED,
    EVENT_STALE_LOCK_RECOVER,
    EVENT_RESTART_REQUEST,
    EVENT_SHUTDOWN_REQUESTED,
    EVENT_DRAIN_COMPLETE,
    EVENT_STOP,
    EVENT_FAILURE,
];

pub(super) fn validate_state(state: &State) -> Result<()> {
    validate_name(&state.state_name, STATE_NAMES, "state")?;
    validate_ref(&state.state_ref, "service FSM state ref")?;
    validate_optional_ref(&state.startup_ref, "service FSM startup ref")?;
    validate_optional_ref(&state.service_lock_ref, "service FSM lock ref")?;
    validate_optional_ref(&state.supervisor_policy_ref, "service FSM supervisor policy ref")
}

pub(super) fn validate_event(event: &Event) -> Result<()> {
    validate_name(&event.event_name, EVENT_NAMES, "event")?;
    validate_optional_ref(&event.startup_ref, "service FSM event startup ref")?;
    validate_optional_ref(&event.service_lock_ref, "service FSM event lock ref")?;
    validate_optional_ref(&event.supervisor_policy_ref, "service FSM event supervisor policy ref")?;
    validate_optional_ref(&event.shutdown_ref, "service FSM shutdown ref")?;
    validate_refs(&event.authority_refs, "service FSM authority ref")?;
    validate_refs(&event.policy_refs, "service FSM policy ref")?;
    validate_refs(&event.resource_refs, "service FSM resource ref")
}

fn validate_name(name: &str, known: &[&str], kind: &str) -> Result<()> {
    if known.contains(&name) {
        Ok(())
    } else {
        Err(ServiceFsmError::NodeFsm(format!("unsupported service FSM {kind} {name}")))
    }
}

pub(super) fn validate_refs(refs: &[String], label: &str) -> Result<()> {
    ensure_count_at_most(refs.len(), MAX_REFS, label)?;
    refs.iter().try_for_each(|reference| validate_ref(reference, label))
}

fn validate_optional_ref(reference: &Option<String>, label: &str) -> Result<()> {
    reference.as_ref().map_or(Ok(()), |reference| validate_ref(reference, label))
}

fn validate_ref(reference: &str, label: &str) -> Result<()> {
    validate_content_ref(reference)
        .map_err(|error| ServiceFsmError::NodeFsm(format!("invalid {label} {reference}: {}", error.shell_display())))
}

//! The transition rules: which evidence each event needs in each state, the next state of a passed
//! event, and the shell intents it requests.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Every reason `event` cannot move `state`, unsorted and possibly repeated.
pub(super) fn transition_diagnostics(state: &State, event: &Event) -> Vec<String> {
    let mut diagnostics = state_diagnostics(state, event);
    diagnostics.extend(event_evidence_diagnostics(event));
    diagnostics
}

fn state_diagnostics(state: &State, event: &Event) -> Vec<String> {
    match (state.state_name.as_str(), event.event_name.as_str()) {
        (STATE_UNINITIALIZED, EVENT_INIT) | (STATE_STOPPED, EVENT_STOP) | (_, EVENT_FAILURE) => Vec::new(),
        (STATE_INITIALIZED, EVENT_STARTUP) => missing_startup(event).into_iter().collect(),
        (STATE_STARTUP_LOCKED, EVENT_ACQUIRE_SERVICE_LOCK) => startup_match_diagnostics(state, event)
            .into_iter()
            .chain(missing_ref(&event.service_lock_ref, "missing-service-lock-ref"))
            .collect(),
        (STATE_SERVICE_LOCK_HELD, EVENT_SERVE) => lock_match_diagnostics(state, event),
        (STATE_SERVING, EVENT_HEARTBEAT) => heartbeat_diagnostics(state, event),
        (STATE_SERVING, EVENT_SHUTDOWN_REQUESTED) => lock_match_diagnostics(state, event)
            .into_iter()
            .chain(missing_ref(&event.shutdown_ref, "missing-shutdown-ref"))
            .collect(),
        (STATE_DRAINING, EVENT_DRAIN_COMPLETE) => drain_diagnostics(state, event),
        (STATE_SERVING, EVENT_DUPLICATE_RUNNER) => vec!["duplicate-runner-preserves-state".to_string()],
        (STATE_SERVING, EVENT_STALE_LOCK_DETECTED) => {
            (!event.stale_lock_observed).then(|| "stale-lock-not-observed".to_string()).into_iter().collect()
        }
        (STATE_STALE_LOCK_RECOVERY_PENDING, EVENT_STALE_LOCK_RECOVER) => {
            missing_ref(&event.supervisor_policy_ref, "stale-lock-recovery-missing-policy")
                .into_iter()
                .chain(startup_match_diagnostics(state, event))
                .collect()
        }
        (STATE_SERVING, EVENT_RESTART_REQUEST) => restart_diagnostics(state, event),
        _ => vec![format!(
            "illegal-service-transition:{}->{}",
            state.state_name, event.event_name
        )],
    }
}

fn heartbeat_diagnostics(state: &State, event: &Event) -> Vec<String> {
    let mut diagnostics = lock_match_diagnostics(state, event);
    if event.heartbeat_tick > state.heartbeat_count.saturating_add(event.max_heartbeat_gap) {
        diagnostics.push("heartbeat-timeout".to_string());
    }
    diagnostics
}

fn drain_diagnostics(state: &State, event: &Event) -> Vec<String> {
    let mut diagnostics = lock_match_diagnostics(state, event);
    if event.pending_inbox > event.drain_bound {
        diagnostics.push("shutdown-drain-bound-exceeded".to_string());
    }
    diagnostics
}

fn restart_diagnostics(state: &State, event: &Event) -> Vec<String> {
    let mut diagnostics: Vec<String> =
        missing_ref(&event.supervisor_policy_ref, "restart-missing-supervisor-policy").into_iter().collect();
    if state.restart_count >= event.max_restarts {
        diagnostics.push("restart-bound-exhausted".to_string());
    }
    diagnostics
}

/// Evidence every event must carry regardless of the state it arrives in.
fn event_evidence_diagnostics(event: &Event) -> Vec<String> {
    let mut diagnostics = Vec::new();
    if event.event_name != EVENT_INIT
        && let Some(note) = missing_startup(event)
    {
        diagnostics.push(note);
    }
    if event.duplicate_runner_observed && event.event_name != EVENT_DUPLICATE_RUNNER {
        diagnostics.push("duplicate-runner-observed-on-non-duplicate-event".to_string());
    }
    if event.event_name == EVENT_SERVE {
        diagnostics.extend(serve_evidence_diagnostics(event));
    }
    diagnostics
}

fn serve_evidence_diagnostics(event: &Event) -> Vec<String> {
    [
        (&event.authority_refs, "serve-missing-authority-ref"),
        (&event.policy_refs, "serve-missing-policy-ref"),
        (&event.resource_refs, "serve-missing-resource-ref"),
    ]
    .into_iter()
    .filter(|(refs, _)| refs.is_empty())
    .map(|(_, diagnostic)| diagnostic.to_string())
    .collect()
}

fn missing_ref(reference: &Option<String>, diagnostic: &str) -> Option<String> {
    reference.is_none().then(|| diagnostic.to_string())
}

fn missing_startup(event: &Event) -> Option<String> {
    missing_ref(&event.startup_ref, "missing-startup-evidence")
}

fn startup_match_diagnostics(state: &State, event: &Event) -> Vec<String> {
    let mut diagnostics: Vec<String> = missing_startup(event).into_iter().collect();
    if state.startup_ref != event.startup_ref {
        diagnostics.push("stale-startup-binding".to_string());
    }
    diagnostics
}

fn lock_match_diagnostics(state: &State, event: &Event) -> Vec<String> {
    let mut diagnostics = startup_match_diagnostics(state, event);
    if state.service_lock_ref != event.service_lock_ref {
        diagnostics.push("service-lock-binding-mismatch".to_string());
    }
    diagnostics
}

/// The state a passed `event` moves `state` to.
pub(super) fn next_state(state: &State, event: &Event) -> State {
    let state_name = next_state_name(state, event);
    let startup_ref = event.startup_ref.clone().or_else(|| state.startup_ref.clone());
    let service_lock_ref = match event.event_name.as_str() {
        EVENT_DRAIN_COMPLETE | EVENT_STOP => None,
        _ => event.service_lock_ref.clone().or_else(|| state.service_lock_ref.clone()),
    };
    let supervisor_policy_ref = event.supervisor_policy_ref.clone().or_else(|| state.supervisor_policy_ref.clone());
    let heartbeat_count = if event.event_name == EVENT_HEARTBEAT {
        event.heartbeat_tick
    } else {
        state.heartbeat_count
    };
    let restart_count = if event.event_name == EVENT_RESTART_REQUEST {
        state.restart_count.saturating_add(1)
    } else {
        state.restart_count
    };
    let state_ref = state_ref(StateRefInput {
        state_name,
        startup_ref: startup_ref.as_deref(),
        service_lock_ref: service_lock_ref.as_deref(),
        heartbeat_count,
        restart_count,
    });
    debug_assert!(!state_name.is_empty());
    debug_assert!(!state_ref.is_empty());
    State {
        state_name: state_name.to_string(),
        state_ref,
        startup_ref,
        service_lock_ref,
        supervisor_policy_ref,
        heartbeat_count,
        restart_count,
    }
}

fn next_state_name<'a>(state: &'a State, event: &Event) -> &'a str {
    match event.event_name.as_str() {
        EVENT_INIT => STATE_INITIALIZED,
        EVENT_STARTUP => STATE_STARTUP_LOCKED,
        EVENT_ACQUIRE_SERVICE_LOCK | EVENT_RESTART_REQUEST => STATE_SERVICE_LOCK_HELD,
        EVENT_SERVE | EVENT_HEARTBEAT => STATE_SERVING,
        EVENT_STALE_LOCK_DETECTED => STATE_STALE_LOCK_RECOVERY_PENDING,
        EVENT_STALE_LOCK_RECOVER => STATE_STALE_LOCK_RECOVERED,
        EVENT_SHUTDOWN_REQUESTED => STATE_DRAINING,
        EVENT_DRAIN_COMPLETE | EVENT_STOP => STATE_STOPPED,
        EVENT_FAILURE => STATE_FAILED,
        _ => state.state_name.as_str(),
    }
}

/// The shell intents a passed `event` requests.
pub(super) fn shell_intents(event: &Event) -> Vec<String> {
    let intents: &[&str] = match event.event_name.as_str() {
        EVENT_ACQUIRE_SERVICE_LOCK => &[INTENT_ACQUIRE_LOCK],
        EVENT_SERVE => &[INTENT_SCAN_INGRESS],
        EVENT_HEARTBEAT => &[INTENT_WRITE_HEARTBEAT],
        EVENT_SHUTDOWN_REQUESTED => &[INTENT_DRAIN_INBOX, INTENT_WRITE_SHUTDOWN],
        EVENT_DRAIN_COMPLETE | EVENT_STOP => &[INTENT_RELEASE_LOCK],
        _ => &[],
    };
    intents.iter().map(|intent| intent.to_string()).collect()
}

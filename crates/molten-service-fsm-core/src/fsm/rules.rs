//! The transition rules: which evidence each event needs in each state, the next state of a passed
//! event, and the shell intents it requests.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Every reason `event` cannot move `state`, unsorted and possibly repeated.
pub(super) fn transition_diagnostics(state: &State, event: &Event) -> Vec<String> {
    let mut diagnostics = Vec::new();
    state_diagnostics(state, event, &mut diagnostics);
    push_event_evidence_diagnostics(event, &mut diagnostics);
    diagnostics
}

fn state_diagnostics(state: &State, event: &Event, diagnostics: &mut impl VecSink<String>) {
    match (state.state_name.as_str(), event.event_name.as_str()) {
        (STATE_UNINITIALIZED, EVENT_INIT) | (STATE_STOPPED, EVENT_STOP) => {}
        (STATE_INITIALIZED, EVENT_STARTUP) => require_startup(event, diagnostics),
        (STATE_STARTUP_LOCKED, EVENT_ACQUIRE_SERVICE_LOCK) => {
            require_startup_match(state, event, diagnostics);
            require_present(&event.service_lock_ref, "missing-service-lock-ref", diagnostics);
        }
        (STATE_SERVICE_LOCK_HELD, EVENT_SERVE) => require_lock_match(state, event, diagnostics),
        (STATE_SERVING, EVENT_HEARTBEAT) => heartbeat_diagnostics(state, event, diagnostics),
        (STATE_SERVING, EVENT_SHUTDOWN_REQUESTED) => {
            require_lock_match(state, event, diagnostics);
            require_present(&event.shutdown_ref, "missing-shutdown-ref", diagnostics);
        }
        (STATE_DRAINING, EVENT_DRAIN_COMPLETE) => drain_diagnostics(state, event, diagnostics),
        (STATE_SERVING, EVENT_DUPLICATE_RUNNER) => {
            diagnostics.push_item("duplicate-runner-preserves-state".to_string());
        }
        (STATE_SERVING, EVENT_STALE_LOCK_DETECTED) => {
            if !event.stale_lock_observed {
                diagnostics.push_item("stale-lock-not-observed".to_string());
            }
        }
        (STATE_STALE_LOCK_RECOVERY_PENDING, EVENT_STALE_LOCK_RECOVER) => {
            require_present(&event.supervisor_policy_ref, "stale-lock-recovery-missing-policy", diagnostics);
            require_startup_match(state, event, diagnostics);
        }
        (STATE_SERVING, EVENT_RESTART_REQUEST) => restart_diagnostics(state, event, diagnostics),
        (_, EVENT_FAILURE) => {}
        _ => diagnostics.push_item(format!("illegal-service-transition:{}->{}", state.state_name, event.event_name)),
    }
}

fn heartbeat_diagnostics(state: &State, event: &Event, diagnostics: &mut impl VecSink<String>) {
    require_lock_match(state, event, diagnostics);
    if event.heartbeat_tick > state.heartbeat_count.saturating_add(event.max_heartbeat_gap) {
        diagnostics.push_item("heartbeat-timeout".to_string());
    }
}

fn drain_diagnostics(state: &State, event: &Event, diagnostics: &mut impl VecSink<String>) {
    require_lock_match(state, event, diagnostics);
    if event.pending_inbox > event.drain_bound {
        diagnostics.push_item("shutdown-drain-bound-exceeded".to_string());
    }
}

fn restart_diagnostics(state: &State, event: &Event, diagnostics: &mut impl VecSink<String>) {
    require_present(&event.supervisor_policy_ref, "restart-missing-supervisor-policy", diagnostics);
    if state.restart_count >= event.max_restarts {
        diagnostics.push_item("restart-bound-exhausted".to_string());
    }
}

/// Evidence every event must carry regardless of the state it arrives in.
fn push_event_evidence_diagnostics(event: &Event, diagnostics: &mut impl VecSink<String>) {
    if event.event_name != EVENT_INIT {
        require_startup(event, diagnostics);
    }
    if event.duplicate_runner_observed && event.event_name != EVENT_DUPLICATE_RUNNER {
        diagnostics.push_item("duplicate-runner-observed-on-non-duplicate-event".to_string());
    }
    if event.event_name == EVENT_SERVE {
        push_serve_evidence_diagnostics(event, diagnostics);
    }
}

fn push_serve_evidence_diagnostics(event: &Event, diagnostics: &mut impl VecSink<String>) {
    let required = [
        (&event.authority_refs, "serve-missing-authority-ref"),
        (&event.policy_refs, "serve-missing-policy-ref"),
        (&event.resource_refs, "serve-missing-resource-ref"),
    ];
    for (refs, diagnostic) in required {
        if refs.is_empty() {
            diagnostics.push_item(diagnostic.to_string());
        }
    }
}

fn require_present(reference: &Option<String>, diagnostic: &str, diagnostics: &mut impl VecSink<String>) {
    if reference.is_none() {
        diagnostics.push_item(diagnostic.to_string());
    }
}

fn require_startup(event: &Event, diagnostics: &mut impl VecSink<String>) {
    require_present(&event.startup_ref, "missing-startup-evidence", diagnostics);
}

fn require_startup_match(state: &State, event: &Event, diagnostics: &mut impl VecSink<String>) {
    require_startup(event, diagnostics);
    if state.startup_ref != event.startup_ref {
        diagnostics.push_item("stale-startup-binding".to_string());
    }
}

fn require_lock_match(state: &State, event: &Event, diagnostics: &mut impl VecSink<String>) {
    require_startup_match(state, event, diagnostics);
    if state.service_lock_ref != event.service_lock_ref {
        diagnostics.push_item("service-lock-binding-mismatch".to_string());
    }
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
    let state_ref =
        state_ref(state_name, startup_ref.as_deref(), service_lock_ref.as_deref(), heartbeat_count, restart_count);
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

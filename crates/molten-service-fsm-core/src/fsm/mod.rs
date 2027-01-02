//! The node service state machine: states, events, the transition decision and its canonical
//! `<node-control-service-fsm-transition-v1 ...>` receipt.
//!
//! A denied event keeps the prior state and requests no shell intent; a passed event moves to the
//! next state and names the shell intents (lock, heartbeat, ingress, drain) the shell performs.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod receipt;
mod rules;
mod shape;

use molten_preserves_core::bounded::*;
use molten_preserves_core::model::*;

use self::receipt::*;
use self::rules::*;
use self::shape::*;
use crate::denial::*;

const SERVICE_FSM_SCHEMA: &str = "molten.node.service-fsm-transition.v1";
const DECISION_PASS: &str = "pass";
const DECISION_DENY: &str = "deny";
const STATE_UNINITIALIZED: &str = "uninitialized";
const STATE_INITIALIZED: &str = "initialized";
const STATE_STARTUP_LOCKED: &str = "startup-locked";
const STATE_SERVICE_LOCK_HELD: &str = "service-lock-held";
const STATE_SERVING: &str = "serving";
const STATE_DRAINING: &str = "draining";
const STATE_STOPPED: &str = "stopped";
const STATE_STALE_LOCK_RECOVERY_PENDING: &str = "stale-lock-recovery-pending";
const STATE_STALE_LOCK_RECOVERED: &str = "stale-lock-recovered";
const STATE_FAILED: &str = "failed";
const EVENT_INIT: &str = "init";
const EVENT_STARTUP: &str = "startup";
const EVENT_ACQUIRE_SERVICE_LOCK: &str = "acquire-service-lock";
const EVENT_SERVE: &str = "serve";
const EVENT_HEARTBEAT: &str = "heartbeat";
const EVENT_DUPLICATE_RUNNER: &str = "duplicate-runner-observed";
const EVENT_STALE_LOCK_DETECTED: &str = "stale-lock-detected";
const EVENT_STALE_LOCK_RECOVER: &str = "stale-lock-recover";
const EVENT_RESTART_REQUEST: &str = "supervisor-restart-request";
const EVENT_SHUTDOWN_REQUESTED: &str = "shutdown-requested";
const EVENT_DRAIN_COMPLETE: &str = "drain-complete";
const EVENT_STOP: &str = "stop";
const EVENT_FAILURE: &str = "failure";
const INTENT_ACQUIRE_LOCK: &str = "acquire-service-lock";
const INTENT_RELEASE_LOCK: &str = "release-service-lock";
const INTENT_WRITE_HEARTBEAT: &str = "write-heartbeat";
const INTENT_SCAN_INGRESS: &str = "scan-ingress";
const INTENT_DRAIN_INBOX: &str = "drain-inbox";
const INTENT_WRITE_SHUTDOWN: &str = "write-shutdown";
const MAX_DIAGNOSTICS: usize = 256;
const MAX_REFS: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    pub state_name: String,
    pub state_ref: String,
    pub startup_ref: Option<String>,
    pub service_lock_ref: Option<String>,
    pub supervisor_policy_ref: Option<String>,
    pub heartbeat_count: u64,
    pub restart_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub event_name: String,
    pub startup_ref: Option<String>,
    pub service_lock_ref: Option<String>,
    pub supervisor_policy_ref: Option<String>,
    pub heartbeat_tick: u64,
    pub max_heartbeat_gap: u64,
    pub pending_inbox: u64,
    pub drain_bound: u64,
    pub max_restarts: u64,
    pub stale_lock_observed: bool,
    pub duplicate_runner_observed: bool,
    pub shutdown_ref: Option<String>,
    pub authority_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
}

/// A transition decision and its canonical receipt, in the caller's value representation `V`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transition<V = PackedValue> {
    pub decision: String,
    pub prior_state_ref: String,
    pub next_state_ref: String,
    pub next_state: State,
    pub shell_intents: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: V,
    pub transition_ref: String,
}

impl<V> Transition<V> {
    /// The same transition with its receipt value converted by `convert`.
    pub fn try_map_value<W, E>(self, convert: impl FnOnce(V) -> Result<W, E>) -> Result<Transition<W>, E> {
        Ok(Transition {
            decision: self.decision,
            prior_state_ref: self.prior_state_ref,
            next_state_ref: self.next_state_ref,
            next_state: self.next_state,
            shell_intents: self.shell_intents,
            diagnostics: self.diagnostics,
            value: convert(self.value)?,
            transition_ref: self.transition_ref,
        })
    }
}

/// Decides `event` in `state` and builds the canonical transition receipt.
// r[impl molten.node_runtime.service_fsm_model]
// r[impl molten.node_runtime.service_fsm_receipts]
// r[impl molten.node_runtime.service_fsm_lock_recovery]
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn evaluate_transition(state: &State, event: &Event) -> Result<Transition> {
    validate_state(state)?;
    validate_event(event)?;
    let mut diagnostics = transition_diagnostics(state, event);
    diagnostics.sort();
    diagnostics.dedup();
    ensure_count_at_most(diagnostics.len(), MAX_DIAGNOSTICS, "service FSM diagnostics")?;
    let is_passed = diagnostics.is_empty();
    let decision = if is_passed { DECISION_PASS } else { DECISION_DENY };
    let (next_state, shell_intents) = if is_passed {
        (next_state(state, event), shell_intents(event))
    } else {
        (state.clone(), Vec::new())
    };
    let value = transition_value(TransitionValueInput {
        state,
        event,
        next: &next_state,
        decision,
        shell_intents: &shell_intents,
        diagnostics: &diagnostics,
    })?;
    let transition_ref = molten_preserves_core::build::canonical_hash(&value);
    debug_assert_eq!(decision == DECISION_PASS, diagnostics.is_empty());
    debug_assert!(!transition_ref.is_empty());
    Ok(Transition {
        decision: decision.to_string(),
        prior_state_ref: state.state_ref.clone(),
        next_state_ref: next_state.state_ref.clone(),
        next_state,
        shell_intents,
        diagnostics,
        value,
        transition_ref,
    })
}

#[cfg(test)]
mod tests;

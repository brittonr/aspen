//! Byte parity of the node service FSM through the `IOValue` facade.
//!
//! Fixture state refs are built here with the rail's `IOValue` builders, as the shell built them
//! before extraction, and every transition receipt is checked against the ref the shell produced.
//! The scenarios and captures are the kernel's own parity modules, mounted here rather than copied.

#[path = "../../../molten-service-fsm-core/src/fsm/tests/cases.rs"]
mod cases;
#[path = "../../../molten-service-fsm-core/src/fsm/tests/goldens.rs"]
mod goldens;

use self::cases::*;
use self::goldens::*;
use super::*;

const STATE_UNINITIALIZED: &str = "uninitialized";
const STATE_INITIALIZED: &str = "initialized";
const STATE_STARTUP_LOCKED: &str = "startup-locked";
const STATE_SERVICE_LOCK_HELD: &str = "service-lock-held";
const STATE_SERVING: &str = "serving";
const STATE_DRAINING: &str = "draining";
const STATE_STOPPED: &str = "stopped";
const STATE_STALE_LOCK_RECOVERY_PENDING: &str = "stale-lock-recovery-pending";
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

fn local_ref(label: &str) -> String {
    molten_preserves_shell::content_ref_from_bytes(label.as_bytes())
}

fn refs(label: &str) -> Vec<String> {
    vec![local_ref(label)]
}

fn field_string(label: molten_preserves_shell::FieldLabel<'static>, value: &str) -> preserves::IOValue {
    molten_preserves_shell::record(label.0, vec![molten_preserves_shell::string(value)])
}

/// The shell's pre-extraction `<node-control-service-fsm-state-v1 ...>` identity of a fresh state.
fn state_ref(name: &str, startup: Option<&str>, lock: Option<&str>) -> String {
    let value = molten_preserves_shell::record("node-control-service-fsm-state-v1", vec![
        field_string(molten_preserves_shell::FieldLabel("state"), name),
        field_string(molten_preserves_shell::FieldLabel("startup"), startup.unwrap_or("none")),
        field_string(molten_preserves_shell::FieldLabel("service-lock"), lock.unwrap_or("none")),
        field_string(molten_preserves_shell::FieldLabel("heartbeat-count"), "0"),
        field_string(molten_preserves_shell::FieldLabel("restart-count"), "0"),
    ]);
    molten_preserves_shell::canonical_hash(&value).expect("state ref")
}

fn state(name: &str, startup: Option<String>, lock: Option<String>) -> State {
    State {
        state_name: name.to_string(),
        state_ref: state_ref(name, startup.as_deref(), lock.as_deref()),
        startup_ref: startup,
        service_lock_ref: lock,
        supervisor_policy_ref: None,
        heartbeat_count: 0,
        restart_count: 0,
    }
}

fn event(name: &str, startup: Option<String>, lock: Option<String>) -> Event {
    Event {
        event_name: name.to_string(),
        startup_ref: startup,
        service_lock_ref: lock,
        supervisor_policy_ref: Some(local_ref("supervisor-policy")),
        heartbeat_tick: 1,
        max_heartbeat_gap: 2,
        pending_inbox: 0,
        drain_bound: 1,
        max_restarts: 1,
        stale_lock_observed: false,
        duplicate_runner_observed: false,
        shutdown_ref: Some(local_ref("shutdown")),
        authority_refs: refs("authority"),
        policy_refs: refs("policy"),
        resource_refs: refs("resource"),
    }
}

// r[verify molten.node_runtime.service_fsm_receipts]
// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn facade_transitions_keep_their_pre_extraction_iovalue_refs() {
    let cases = transitions();
    assert_eq!(cases.len(), TRANSITIONS.len());
    for ((label, state, event), (expected_label, prior, next, transition_ref, decision)) in
        cases.iter().zip(TRANSITIONS)
    {
        assert_eq!(label, expected_label);
        let transition = evaluate_transition(state, event).expect(label);
        assert_eq!(transition.prior_state_ref, *prior, "{label} prior state");
        assert_eq!(transition.next_state_ref, *next, "{label} next state");
        assert_eq!(transition.transition_ref, *transition_ref, "{label} transition");
        assert_eq!(transition.decision, *decision, "{label} decision");
        let value_ref = molten_preserves_shell::canonical_hash(&transition.value).expect("value ref");
        assert_eq!(value_ref, *transition_ref, "{label} IOValue bytes");
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn facade_rejections_keep_their_pre_extraction_failures() {
    let cases = rejections();
    assert_eq!(cases.len(), REJECTIONS.len());
    for ((label, state, event), (expected_label, message)) in cases.iter().zip(REJECTIONS) {
        assert_eq!(label, expected_label);
        let error = evaluate_transition(state, event).expect_err(label);
        assert!(matches!(error, molten_node_host::error::Failure::InvalidHarness(_)), "{label} class");
        // The shell rendered its `InvalidHarness` failure with this prefix before extraction.
        assert_eq!(error.to_string(), format!("invalid harness artifact: {message}"), "{label} message");
    }
}

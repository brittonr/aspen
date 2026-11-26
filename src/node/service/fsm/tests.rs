//! Byte parity of the node service FSM through the `IOValue` facade.
//!
//! Fixture state refs are built here with the rail's `IOValue` builders, as the shell built them
//! before extraction, and every transition receipt is checked against the ref the shell produced.

#[path = "cases.rs"]
mod cases;

use self::cases::*;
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

/// `(label, transition ref, decision)` the shell produced before extraction.
const TRANSITIONS: &[(&str, &str, &str)] = &[
    ("init", "blake3:abcd5329bdb7c79cef498fda4d70917bb5677b07e9b0b6f6b2e2c5268fae110f", "pass"),
    ("startup", "blake3:0742ba6a57f7b73f5f449ec516ba5e8b8fbf8770b3660e3801a01927ac049dda", "pass"),
    ("acquire", "blake3:43ca27df8b7cfe09d4f65ce99909f96ef35435d5af6350a79e38998b3d1cdcaf", "pass"),
    (
        "acquire-missing-lock",
        "blake3:6fa3c05fe0fe74b5a689cb44694b70bbea70710b0fb3ddd5b966ba077696d31c",
        "deny",
    ),
    ("serve", "blake3:2e07b975afd879015f24b7e91c4afad607d40bdcb8e6028c6455e4b5bf993c2e", "pass"),
    (
        "serve-without-startup",
        "blake3:30221d7d247fb2d9c9ec127e4cf243460fb6779480e95e485625d3ff3f185964",
        "deny",
    ),
    ("heartbeat", "blake3:d8032ad30d9c570eef669b19a6e6d2d511f63d984538d61b15b2beedbca3d402", "pass"),
    ("shutdown", "blake3:621f3dafd1c672723573d8568202dfa151e188775886efd63aa4fe07d1bfa143", "pass"),
    ("drain", "blake3:ad1344d5e04167892663ae9ca11c6d273f212554db571d1bf3cbac2efd55afe2", "pass"),
    ("duplicate", "blake3:1848bb8d8c81185bedc3bf8653df276a428d452b820b25dc2dd959315b980118", "deny"),
    (
        "stale-detected-unobserved",
        "blake3:f1c80f2c0f9ffb7b7da0ce1a4e245bb85a36b43f0ee4d57cb3222bb7f0de277f",
        "deny",
    ),
    ("stale-recover", "blake3:a5b1c53a539d06d8fb67068d176b9e779aa696c42ef7d333969f03bfa78d36bc", "pass"),
    ("restart", "blake3:f62eabf9f808eaad19fe9b82699ae8a1e709c42a123bb00cce4d63492f725176", "pass"),
    ("stop", "blake3:73ade3a63992d425fb2ae413618b2d3c3992d72a83a3fd7e86591b7d7d7533b8", "pass"),
    ("failure", "blake3:68c8aa214a30650d858559e00a4e88781f33ce302efd0bb440658b1c58def6c3", "pass"),
    ("illegal", "blake3:8ead73192ec5076f0d42f73b30ae4b6e3c6518c64f0390a977f572f3ac12d7e0", "deny"),
    (
        "heartbeat-timeout",
        "blake3:8496621ad8a33bbdae03073521fe545be79947d576b7f97a4502fd5c2a014152",
        "deny",
    ),
    (
        "shutdown-missing-ref",
        "blake3:c7f55b64b7fb9dd17dcc18866df327299966594bf8e57611f49740fe5b7c227d",
        "deny",
    ),
    ("drain-bound", "blake3:565e12194599ca52272b018665c0c793db7967e55f2857e57a6be88b405426cc", "deny"),
    ("stale-detected", "blake3:0f79d53ab59df79ef5cfe49e377403fcf671d70adfce3ee99f1c3166e4e90b94", "pass"),
    (
        "stale-recover-missing-policy",
        "blake3:556e3d639fa5bd9aa0c5ee8e2d7243a66d7d1e9e8824dc4a8c34ce4bf6239fcb",
        "deny",
    ),
    (
        "restart-exhausted",
        "blake3:fb07d5d41e8d821758688c23926433534f95afb49e70bc339524ccc0dc81a5a5",
        "deny",
    ),
    (
        "restart-missing-policy",
        "blake3:9eaa94c3befe5d9fe76a3e9efd8ed1edfe5e932709c0f91db3499321044bfa86",
        "deny",
    ),
    ("duplicate-flag", "blake3:5cf7f075e992d805d3088cf4b75cb50a0ddc15be1ab992e327c7ae1e0e6fd89c", "deny"),
    ("serve-bare", "blake3:b804d4c11153746e3190767e06d9879d8500c47c28a0d92f64a30324daaf7362", "deny"),
];

/// `(label, rendered shell failure)` the shell produced before extraction.
const REJECTIONS: &[(&str, &str)] = &[
    ("bad-state", "invalid harness artifact: unsupported service FSM state bogus"),
    ("bad-event", "invalid harness artifact: unsupported service FSM event bogus"),
    (
        "bad-state-ref",
        "invalid harness artifact: invalid service FSM state ref blake3:short: invalid harness artifact: content ref \
         must be blake3:<64 lowercase hex chars>, got blake3:short",
    ),
    (
        "bad-authority",
        "invalid harness artifact: invalid service FSM authority ref sha256:nope: invalid harness artifact: content \
         ref must start with blake3:, got sha256:nope",
    ),
    ("too-many-policy", "invalid harness artifact: service FSM policy ref count 129 exceeds maximum 128"),
    (
        "bad-shutdown",
        "invalid harness artifact: invalid service FSM shutdown ref : invalid harness artifact: content ref must start \
         with blake3:, got ",
    ),
];

fn local_ref(label: &str) -> String {
    crate::preserves_rail::content_ref_from_bytes(label.as_bytes())
}

fn refs(label: &str) -> Vec<String> {
    vec![local_ref(label)]
}

fn field_string(label: &'static str, value: &str) -> preserves::IOValue {
    crate::preserves_rail::record(label, vec![crate::preserves_rail::string(value)])
}

/// The shell's pre-extraction `<node-control-service-fsm-state-v1 ...>` identity of a fresh state.
fn state_ref(name: &str, startup: Option<&str>, lock: Option<&str>) -> String {
    let value = crate::preserves_rail::record("node-control-service-fsm-state-v1", vec![
        field_string("state", name),
        field_string("startup", startup.unwrap_or("none")),
        field_string("service-lock", lock.unwrap_or("none")),
        field_string("heartbeat-count", "0"),
        field_string("restart-count", "0"),
    ]);
    crate::preserves_rail::canonical_hash(&value).expect("state ref")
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
    for ((label, state, event), (expected_label, transition_ref, decision)) in cases.iter().zip(TRANSITIONS) {
        assert_eq!(label, expected_label);
        let transition = evaluate_transition(state, event).expect(label);
        assert_eq!(transition.transition_ref, *transition_ref, "{label} transition");
        assert_eq!(transition.decision, *decision, "{label} decision");
        let value_ref = crate::preserves_rail::canonical_hash(&transition.value).expect("value ref");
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
        assert!(matches!(error, crate::error::Failure::InvalidHarness(_)), "{label} class");
        assert_eq!(error.to_string(), *message, "{label} message");
    }
}

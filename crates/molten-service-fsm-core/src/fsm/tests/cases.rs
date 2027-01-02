//! The transition scenarios whose receipts were captured from the shell before extraction: every
//! pass and deny branch of the state machine, plus inputs the validators reject.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// `(label, state, event)` for every pass and deny branch.
pub(super) fn transitions() -> Vec<(&'static str, State, Event)> {
    let mut cases = traces();
    cases.extend(denials());
    cases
}

fn traces() -> Vec<(&'static str, State, Event)> {
    let s = local_ref("startup");
    let l = local_ref("lock");
    let serving = state(STATE_SERVING, Some(s.clone()), Some(l.clone()));
    let pending = state(STATE_STALE_LOCK_RECOVERY_PENDING, Some(s.clone()), Some(l.clone()));
    let startup_locked = state(STATE_STARTUP_LOCKED, Some(s.clone()), None);
    let lock_held = state(STATE_SERVICE_LOCK_HELD, Some(s.clone()), Some(l.clone()));
    let draining = state(STATE_DRAINING, Some(s.clone()), Some(l.clone()));
    assert_eq!(serving.state_name, STATE_SERVING);
    assert_eq!(draining.state_name, STATE_DRAINING);
    vec![
        ("init", state(STATE_UNINITIALIZED, None, None), event(EVENT_INIT, None, None)),
        ("startup", state(STATE_INITIALIZED, None, None), event(EVENT_STARTUP, Some(s.clone()), None)),
        (
            "acquire",
            startup_locked.clone(),
            event(EVENT_ACQUIRE_SERVICE_LOCK, Some(s.clone()), Some(l.clone())),
        ),
        ("acquire-missing-lock", startup_locked, event(EVENT_ACQUIRE_SERVICE_LOCK, Some(s.clone()), None)),
        ("serve", lock_held, event(EVENT_SERVE, Some(s.clone()), Some(l.clone()))),
        (
            "serve-without-startup",
            state(STATE_SERVICE_LOCK_HELD, None, Some(l.clone())),
            event(EVENT_SERVE, None, Some(l.clone())),
        ),
        ("heartbeat", serving.clone(), event(EVENT_HEARTBEAT, Some(s.clone()), Some(l.clone()))),
        ("shutdown", serving.clone(), event(EVENT_SHUTDOWN_REQUESTED, Some(s.clone()), Some(l.clone()))),
        ("drain", draining, event(EVENT_DRAIN_COMPLETE, Some(s.clone()), Some(l.clone()))),
        ("duplicate", serving.clone(), event(EVENT_DUPLICATE_RUNNER, Some(s.clone()), Some(l.clone()))),
        (
            "stale-detected-unobserved",
            serving.clone(),
            event(EVENT_STALE_LOCK_DETECTED, Some(s.clone()), None),
        ),
        ("stale-recover", pending, event(EVENT_STALE_LOCK_RECOVER, Some(s.clone()), Some(l.clone()))),
        ("restart", serving.clone(), event(EVENT_RESTART_REQUEST, Some(s.clone()), Some(l.clone()))),
        ("stop", state(STATE_STOPPED, Some(s.clone()), None), event(EVENT_STOP, Some(s.clone()), None)),
        ("failure", serving, event(EVENT_FAILURE, Some(s.clone()), Some(l.clone()))),
        ("illegal", state(STATE_INITIALIZED, None, None), event(EVENT_SERVE, Some(s), Some(l))),
    ]
}

fn denials() -> Vec<(&'static str, State, Event)> {
    let s = local_ref("startup");
    let l = local_ref("lock");
    let serving = state(STATE_SERVING, Some(s.clone()), Some(l.clone()));
    let pending = state(STATE_STALE_LOCK_RECOVERY_PENDING, Some(s.clone()), Some(l.clone()));
    let serving_event = |name: &str| event(name, Some(s.clone()), Some(l.clone()));
    let mut heartbeat_timeout = serving_event(EVENT_HEARTBEAT);
    heartbeat_timeout.heartbeat_tick = 5;
    let mut shutdown_missing = serving_event(EVENT_SHUTDOWN_REQUESTED);
    shutdown_missing.shutdown_ref = None;
    let mut drain_bound = serving_event(EVENT_DRAIN_COMPLETE);
    drain_bound.pending_inbox = 2;
    let mut stale_observed = event(EVENT_STALE_LOCK_DETECTED, Some(s.clone()), None);
    stale_observed.stale_lock_observed = true;
    let mut stale_no_policy = serving_event(EVENT_STALE_LOCK_RECOVER);
    stale_no_policy.supervisor_policy_ref = None;
    let mut exhausted = serving.clone();
    exhausted.restart_count = 1;
    let mut restart_no_policy = serving_event(EVENT_RESTART_REQUEST);
    restart_no_policy.supervisor_policy_ref = None;
    let mut duplicate_flag = serving_event(EVENT_HEARTBEAT);
    duplicate_flag.duplicate_runner_observed = true;
    let mut serve_bare = event(EVENT_SERVE, Some(s.clone()), Some(local_ref("other-lock")));
    serve_bare.authority_refs.clear();
    serve_bare.policy_refs.clear();
    serve_bare.resource_refs.clear();
    let other_lock_held = state(STATE_SERVICE_LOCK_HELD, Some(local_ref("other")), Some(l.clone()));
    assert!(serve_bare.authority_refs.is_empty());
    assert_eq!(exhausted.restart_count, 1);
    vec![
        ("heartbeat-timeout", serving.clone(), heartbeat_timeout),
        ("shutdown-missing-ref", serving.clone(), shutdown_missing),
        ("drain-bound", state(STATE_DRAINING, Some(s.clone()), Some(l.clone())), drain_bound),
        ("stale-detected", serving.clone(), stale_observed),
        ("stale-recover-missing-policy", pending, stale_no_policy),
        ("restart-exhausted", exhausted, serving_event(EVENT_RESTART_REQUEST)),
        ("restart-missing-policy", serving.clone(), restart_no_policy),
        ("duplicate-flag", serving, duplicate_flag),
        ("serve-bare", other_lock_held, serve_bare),
    ]
}

/// `(label, state, event)` the validators reject before any transition.
pub(super) fn rejections() -> Vec<(&'static str, State, Event)> {
    let s = local_ref("startup");
    let serving = state(STATE_SERVING, Some(s.clone()), None);
    let serve = event(EVENT_SERVE, Some(s), None);
    let mut bad_state = serving.clone();
    bad_state.state_name = "bogus".to_string();
    let mut bad_event = serve.clone();
    bad_event.event_name = "bogus".to_string();
    let mut bad_ref_state = serving.clone();
    bad_ref_state.state_ref = "blake3:short".to_string();
    let mut bad_authority = serve.clone();
    bad_authority.authority_refs = vec!["sha256:nope".to_string()];
    let mut too_many = serve.clone();
    too_many.policy_refs = vec![local_ref("p"); 129];
    let mut bad_shutdown = serve.clone();
    bad_shutdown.shutdown_ref = Some(String::new());
    assert_eq!(too_many.policy_refs.len(), 129);
    assert_eq!(bad_state.state_name, "bogus");
    vec![
        ("bad-state", bad_state, serve.clone()),
        ("bad-event", serving.clone(), bad_event),
        ("bad-state-ref", bad_ref_state, serve),
        ("bad-authority", serving.clone(), bad_authority),
        ("too-many-policy", serving.clone(), too_many),
        ("bad-shutdown", serving, bad_shutdown),
    ]
}

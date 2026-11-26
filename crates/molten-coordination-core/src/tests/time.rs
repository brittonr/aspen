//! Sample admission, lease expiry, and clock basis changes, with their refusals.

use super::support::content_ref;
use super::support::leased_state;
use crate::error::CoordinationError;
use crate::time::CoordinationTimeSample;
use crate::time::SharedClockReading;
use crate::time::admit_time_sample;
use crate::time::clock_transition_samples;
use crate::time::lease_expiry;
use crate::time::rebase_coordination_time;
use crate::vocab::DEFAULT_COORDINATION_LEASE_TICKS;
use crate::vocab::MAX_COORDINATION_LEASE_TICKS;
use crate::vocab::MAX_COORDINATION_TIME_TICKS;

fn sample(digit: char, ticks: u64) -> CoordinationTimeSample {
    CoordinationTimeSample {
        time_basis_ref: content_ref(digit),
        ticks,
    }
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
// r[verify molten.coordination.truthful_tokens_assertions_and_expiry]
#[test]
fn samples_on_the_committed_basis_are_admitted_and_others_are_refused() {
    let state = leased_state(50, 80, 90);
    assert_eq!(admit_time_sample(&state, &sample('a', 50)), Ok(50));
    assert_eq!(
        admit_time_sample(&state, &sample('a', MAX_COORDINATION_TIME_TICKS)),
        Ok(MAX_COORDINATION_TIME_TICKS)
    );
    let mismatch = admit_time_sample(&state, &sample('b', 60)).expect_err("other basis");
    assert!(matches!(mismatch, CoordinationError::TimeBasisMismatch { .. }), "{mismatch}");
    assert!(mismatch.to_string().contains("does not match committed time basis"));
    let regression = admit_time_sample(&state, &sample('a', 49)).expect_err("regressing sample");
    assert_eq!(regression.to_string(), "coordination clock sample 49 regresses below committed time 50");
    let exhausted = admit_time_sample(&state, &sample('a', MAX_COORDINATION_TIME_TICKS + 1)).expect_err("exhausted");
    assert!(matches!(exhausted, CoordinationError::TimeExhausted { .. }), "{exhausted}");
}

// r[verify molten.coordination.truthful_tokens_assertions_and_expiry]
#[test]
fn lease_expiry_is_bounded_and_defaults_when_no_ttl_is_requested() {
    assert_eq!(lease_expiry(None, 10), Ok(10 + DEFAULT_COORDINATION_LEASE_TICKS));
    assert_eq!(lease_expiry(Some(5), 10), Ok(15));
    assert_eq!(lease_expiry(Some(MAX_COORDINATION_LEASE_TICKS), 0), Ok(MAX_COORDINATION_LEASE_TICKS));
    assert_eq!(lease_expiry(Some(0), 10), Err(CoordinationError::LeaseTtl { ttl: 0 }));
    let too_long = lease_expiry(Some(MAX_COORDINATION_LEASE_TICKS + 1), 10).expect_err("too long");
    assert_eq!(
        too_long.to_string(),
        format!(
            "coordination lease ttl {} must be within 1..={MAX_COORDINATION_LEASE_TICKS} clock ticks",
            MAX_COORDINATION_LEASE_TICKS + 1
        )
    );
    let overflow = lease_expiry(Some(2), u64::MAX - 1).expect_err("overflow");
    assert_eq!(overflow.to_string(), "coordination lease expiry overflows clock ticks");
}

// r[verify molten.coordination.truthful_tokens_assertions_and_expiry]
#[test]
fn clock_basis_change_reanchors_leases_with_their_remaining_ttl() {
    let state = leased_state(100, 150, 400);
    let reading = SharedClockReading {
        retiring_ticks: 155,
        next_ticks: 5,
    };
    let (from, to) = clock_transition_samples(&state, &content_ref('b'), reading).expect("samples");
    assert_eq!(from, sample('a', 155));
    assert_eq!(to, sample('b', 5));
    let next = rebase_coordination_time(&state, &from, &to).expect("rebased");
    assert_eq!(next.time_basis_ref, content_ref('b'));
    assert_eq!(next.time_ticks, 5);
    assert_eq!(next.locks["resource:lock"].lease_expires_at, 5, "an expired lease stays expired");
    assert_eq!(next.elections["election:leader"].lease_expires_at, 5 + (400 - 155));
    assert_eq!(next.next_fencing_token, state.next_fencing_token);
    assert_eq!(next.locks["resource:lock"].token_ref, state.locks["resource:lock"].token_ref);
}

// r[verify molten.coordination.truthful_tokens_assertions_and_expiry]
#[test]
fn clock_basis_change_refuses_regressing_readings_and_unrepresentable_or_malformed_bases() {
    let state = leased_state(100, 150, 400);
    let regressing = SharedClockReading {
        retiring_ticks: 99,
        next_ticks: 5,
    };
    let error = clock_transition_samples(&state, &content_ref('b'), regressing).expect_err("regressing");
    assert_eq!(error.to_string(), "coordination retiring clock reading 99 regresses below committed time 100");
    let from = sample('a', 100);
    let exhausted = rebase_coordination_time(&state, &from, &sample('b', MAX_COORDINATION_TIME_TICKS + 1));
    assert!(matches!(exhausted, Err(CoordinationError::TimeExhausted { .. })));
    let empty = CoordinationTimeSample {
        time_basis_ref: String::new(),
        ticks: 1,
    };
    let error = rebase_coordination_time(&state, &from, &empty).expect_err("empty basis");
    assert_eq!(error.to_string(), "coordination clock transition basis ref must not be empty");
    let malformed = CoordinationTimeSample {
        time_basis_ref: "sha256:00".to_owned(),
        ticks: 1,
    };
    let error = rebase_coordination_time(&state, &from, &malformed).expect_err("malformed basis");
    assert!(matches!(error, CoordinationError::ContentRef { .. }), "{error}");
    let overflow = rebase_coordination_time(&leased_state(0, u64::MAX, 0), &sample('a', 0), &sample('b', 1));
    assert_eq!(overflow, Err(CoordinationError::Denied("coordination lease re-anchoring overflows clock ticks")));
}

// r[verify molten.coordination.truthful_tokens_assertions_and_expiry]
/// Drawn chains of basis changes, each translated through one shared reading at a later instant:
/// the remaining TTL shrinks by exactly the elapsed time (saturating at zero) and never grows.
#[hegel::test(test_cases = 64)]
fn hegel_repeated_basis_changes_never_extend_a_lease(tc: hegel::TestCase) {
    let ticks = |max: u64| hegel::generators::integers::<u64>().min_value(0).max_value(max);
    let now = tc.draw(ticks(1_000_000));
    let ttl = tc.draw(ticks(MAX_COORDINATION_LEASE_TICKS));
    let mut state = leased_state(now, now + ttl, now);
    let mut remaining = ttl;
    let rounds = tc.draw(ticks(6));
    for round in 0..rounds {
        let elapsed = tc.draw(ticks(1_000));
        let next_start = tc.draw(ticks(1_000_000));
        let reading = SharedClockReading {
            retiring_ticks: state.time_ticks + elapsed,
            next_ticks: next_start,
        };
        let digit = if round % 2 == 0 { 'b' } else { 'c' };
        let (from, to) = clock_transition_samples(&state, &content_ref(digit), reading).expect("samples");
        state = rebase_coordination_time(&state, &from, &to).expect("rebased");
        let after = state.locks["resource:lock"].lease_expires_at - state.time_ticks;
        assert_eq!(after, remaining.saturating_sub(elapsed));
        assert_eq!(state.elections["election:leader"].lease_expires_at, state.time_ticks);
        remaining = after;
    }
}

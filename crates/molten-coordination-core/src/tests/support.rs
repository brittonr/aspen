//! Shared fixtures: canonical refs and a committed state with one lock and one election lease.

use crate::state::CoordinationState;
use crate::state::ElectionState;
use crate::state::LockState;

/// A canonical-shaped content ref whose digest repeats `digit`.
pub(super) fn content_ref(digit: char) -> String {
    format!("blake3:{}", core::iter::repeat_n(digit, 64).collect::<String>())
}

/// Committed state on basis `a` at `now`, holding a lock and a leader term that expire at the given
/// ticks.
pub(super) fn leased_state(now: u64, lock_expiry: u64, election_expiry: u64) -> CoordinationState {
    let mut state = CoordinationState {
        next_fencing_token: 3,
        time_basis_ref: content_ref('a'),
        time_ticks: now,
        ..CoordinationState::default()
    };
    state.locks.insert("resource:lock".to_owned(), LockState {
        owner: "holder".to_owned(),
        token: 1,
        token_ref: content_ref('1'),
        lease_epoch: 1,
        lease_expires_at: lock_expiry,
    });
    state.elections.insert("election:leader".to_owned(), ElectionState {
        leader: "leader".to_owned(),
        token: 2,
        token_ref: content_ref('2'),
        lease_expires_at: election_expiry,
    });
    state
}

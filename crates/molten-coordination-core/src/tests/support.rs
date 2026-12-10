//! Shared fixtures: canonical refs and a committed state with one lock and one election lease.

/// A canonical-shaped content ref whose digest repeats `digit`.
pub(super) fn content_ref(digit: char) -> String {
    format!("blake3:{}", core::iter::repeat_n(digit, 64).collect::<String>())
}

/// Committed state on basis `a` at `now`, holding a lock and a leader term that expire at the given
/// ticks.
pub(super) fn leased_state(now: u64, lock_expiry: u64, election_expiry: u64) -> crate::committed::CoordinationState {
    let mut state = crate::committed::CoordinationState {
        next_fencing_token: 3,
        time_basis_ref: content_ref('a'),
        time_ticks: now,
        ..crate::committed::CoordinationState::default()
    };
    state.locks.insert("resource:lock".to_owned(), crate::committed::LockState {
        owner: "holder".to_owned(),
        token: 1,
        token_ref: content_ref('1'),
        lease_epoch: 1,
        lease_expires_at: lock_expiry,
    });
    state.elections.insert("election:leader".to_owned(), crate::committed::ElectionState {
        leader: "leader".to_owned(),
        token: 2,
        token_ref: content_ref('2'),
        lease_expires_at: election_expiry,
    });
    state
}

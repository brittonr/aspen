//! Shared fixtures: canonical refs and a committed state with one lock and one election lease.

/// A canonical-shaped content ref whose digest repeats `digit`.
pub(super) fn content_ref(digit: char) -> String {
    format!("blake3:{}", core::iter::repeat_n(digit, 64).collect::<String>())
}

#[derive(Clone, Copy)]
pub(super) struct LeaseExpiries {
    pub(super) now: u64,
    pub(super) lock_expiry: u64,
    pub(super) election_expiry: u64,
}

/// Committed state on basis `a` at `now`, holding a lock and a leader term that expire at the given
/// ticks.
pub(super) fn leased_state(expiries: LeaseExpiries) -> crate::committed::ControlState {
    let mut state = crate::committed::ControlState {
        next_fencing_token: 3,
        time_basis_ref: content_ref('a'),
        time_ticks: expiries.now,
        ..crate::committed::ControlState::default()
    };
    state.locks.insert("resource:lock".to_owned(), crate::committed::LockState {
        owner: "holder".to_owned(),
        token: 1,
        token_ref: content_ref('1'),
        lease_epoch: 1,
        lease_expires_at: expiries.lock_expiry,
    });
    state.elections.insert("election:leader".to_owned(), crate::committed::ElectionState {
        leader: "leader".to_owned(),
        token: 2,
        token_ref: content_ref('2'),
        lease_expires_at: expiries.election_expiry,
    });
    assert_eq!(state.locks.len(), 1);
    assert_eq!(state.elections.len(), 1);
    state
}

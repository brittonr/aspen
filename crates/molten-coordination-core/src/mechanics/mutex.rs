//! Lock acquire and release, and lease expiry for locks and leader terms.

// r[impl molten.coordination.truthful_tokens_assertions_and_expiry]
/// Claims the lock with a lease bounded on the coordination clock. The lock entry is inserted at
/// commit, carrying the fencing token bound to the commit receipt.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(super) fn prepare_lock_acquire(
    committed: super::Committed<'_>,
    request: &crate::petition::ControlRequest,
    now: u64,
) -> crate::denial::Result<super::PreparedMutation> {
    if let Some(lock) = committed.state.locks.get(&request.key) {
        return Err(invalid!(
            "coordination lock {} already held by {} until clock tick {}",
            request.key,
            lock.owner,
            lock.lease_expires_at
        ));
    }
    let lease = super::body::payload_lease_expiry(request.payload.as_ref(), now)?;
    let (state, claim) = super::claim_fencing_token(committed, request, super::FencingTokenGrant {
        service: crate::vocab::SERVICE_LOCK,
        owner: &request.client_session,
        lease_expires_at: lease,
    })?;
    debug_assert!(claim.token > 0);
    debug_assert_eq!(claim.lease_expires_at, lease);
    Ok(super::PreparedMutation {
        state,
        status_fact: molten_preserves_core::build::record("lock-held", vec![
            molten_preserves_core::build::string(&request.key),
            molten_preserves_core::build::string(&claim.owner),
            molten_preserves_core::build::u64_value(claim.token),
            molten_preserves_core::build::u64_value(claim.lease_expires_at),
        ]),
        token_claim: Some(claim),
        checks: vec![
            ("fencing-token-monotonic", "pass"),
            ("lock-lease-held", "pass"),
            ("lease-bounded", "pass"),
        ],
    })
}

/// The holder, token, expiry, and status label of the lease `request` names, removed from `state`.
struct ExpiredLease {
    holder: String,
    token: u64,
    expires_at: u64,
    label: &'static str,
}

fn take_lease(
    mut state: crate::committed::ControlState,
    request: &crate::petition::ControlRequest,
) -> crate::denial::Result<(crate::committed::ControlState, ExpiredLease)> {
    match request.service.as_str() {
        crate::vocab::SERVICE_LOCK => {
            let lock = state
                .locks
                .remove(&request.key)
                .ok_or(crate::denial::ControlError::Denied("coordination lock is not held"))?;
            Ok((state, ExpiredLease {
                holder: lock.owner,
                token: lock.token,
                expires_at: lock.lease_expires_at,
                label: "lock-expired",
            }))
        }
        crate::vocab::SERVICE_ELECTION => {
            let election = state
                .elections
                .remove(&request.key)
                .ok_or(crate::denial::ControlError::Denied("coordination election has no leader"))?;
            Ok((state, ExpiredLease {
                holder: election.leader,
                token: election.token,
                expires_at: election.lease_expires_at,
                label: "leader-expired",
            }))
        }
        other => Err(invalid!("coordination service {other} has no lease")),
    }
}

// r[impl molten.coordination.truthful_tokens_assertions_and_expiry]
/// Removes a lock or leader whose lease expiry the coordination clock sample `now` has reached, so
/// a crashed holder cannot wedge the key. Requests present no time (an `expire` payload is denied)
/// and other mutations do not age a lease: only the shell-owned clock does. The holder's fencing
/// token is never reissued.
pub(super) fn prepare_lease_expiry(
    committed: super::Committed<'_>,
    request: &crate::petition::ControlRequest,
    now: u64,
) -> crate::denial::Result<super::PreparedMutation> {
    if request.payload.is_some() {
        return Err(crate::denial::ControlError::Denied(
            "coordination expire takes no payload; time comes only from the coordination clock",
        ));
    }
    let (state, lease) = take_lease(committed.state.clone(), request)?;
    if now < lease.expires_at {
        return Err(invalid!(
            "coordination {} lease for {} held by {} is unexpired: expires at clock tick {}, coordination clock reads {now}",
            request.service,
            request.key,
            lease.holder,
            lease.expires_at
        ));
    }
    let fact = molten_preserves_core::build::record(lease.label, vec![
        molten_preserves_core::build::string(&request.key),
        molten_preserves_core::build::string(&lease.holder),
        molten_preserves_core::build::u64_value(lease.token),
        molten_preserves_core::build::u64_value(lease.expires_at),
    ]);
    debug_assert!(now >= lease.expires_at);
    debug_assert!(request.payload.is_none());
    Ok(super::PreparedMutation::untokened(state, fact, &[
        ("lease-expiry-checked", "pass"),
        ("shell-clock-sampled", "pass"),
    ]))
}

pub(super) fn prepare_lock_release(
    committed: super::Committed<'_>,
    request: &crate::petition::ControlRequest,
) -> crate::denial::Result<super::PreparedMutation> {
    let token = super::body::payload_token(request)?;
    let lock = committed
        .state
        .locks
        .get(&request.key)
        .ok_or(crate::denial::ControlError::Denied("coordination lock is not held"))?;
    if token != lock.token {
        return Err(invalid!("stale fencing token {token}; current token is {}", lock.token));
    }
    if request.client_session != lock.owner {
        return Err(crate::denial::ControlError::Denied("coordination lock release owner mismatch"));
    }
    let mut state = committed.state.clone();
    state.locks.remove(&request.key);
    debug_assert_eq!(token, lock.token);
    debug_assert!(!state.locks.contains_key(&request.key));
    let fact = molten_preserves_core::build::record("lock-free", vec![
        molten_preserves_core::build::string(&request.key),
        molten_preserves_core::build::u64_value(token),
    ]);
    Ok(super::PreparedMutation::untokened(state, fact, &[
        ("stale-token-checked", "pass"),
        ("lock-release", "pass"),
    ]))
}

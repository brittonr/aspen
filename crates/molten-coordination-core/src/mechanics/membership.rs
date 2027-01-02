//! Leader election and resignation, barriers, and the service registry.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(super) fn prepare_election(
    committed: super::Committed<'_>,
    request: &crate::petition::ControlRequest,
    now: u64,
) -> crate::denial::Result<super::PreparedMutation> {
    let (leader, lease_payload) = super::body::election_candidacy(request)?;
    if let Some(existing) = committed.state.elections.get(&request.key) {
        if existing.leader == leader {
            return Err(crate::denial::ControlError::Denied("coordination election already has same leader"));
        }
        return Err(invalid!(
            "coordination election already led by {} until clock tick {}",
            existing.leader,
            existing.lease_expires_at
        ));
    }
    let lease = super::body::payload_lease_expiry(lease_payload.as_ref(), now)?;
    let (state, claim) = super::claim_fencing_token(committed, request, super::FencingTokenGrant {
        service: crate::vocab::SERVICE_ELECTION,
        owner: &leader,
        lease_expires_at: lease,
    })?;
    debug_assert!(claim.token > 0);
    debug_assert_eq!(claim.lease_expires_at, lease);
    Ok(super::PreparedMutation {
        state,
        status_fact: molten_preserves_core::build::record("leader", vec![
            molten_preserves_core::build::string(&request.key),
            molten_preserves_core::build::string(&leader),
            molten_preserves_core::build::u64_value(claim.token),
            molten_preserves_core::build::u64_value(claim.lease_expires_at),
        ]),
        token_claim: Some(claim),
        checks: vec![
            ("election-single-leader", "pass"),
            ("fencing-token-monotonic", "pass"),
            ("lease-bounded", "pass"),
        ],
    })
}

// r[impl molten.coordination.truthful_tokens_assertions_and_expiry]
/// The current leader steps down by presenting its fencing token; any other session is denied.
pub(super) fn prepare_election_resign(
    committed: super::Committed<'_>,
    request: &crate::petition::ControlRequest,
) -> crate::denial::Result<super::PreparedMutation> {
    let token = super::body::payload_token(request)?;
    let election = committed
        .state
        .elections
        .get(&request.key)
        .ok_or(crate::denial::ControlError::Denied("coordination election has no leader"))?;
    if request.client_session != election.leader {
        return Err(invalid!(
            "coordination election resignation by non-leader {}; leader is {}",
            request.client_session,
            election.leader
        ));
    }
    if token != election.token {
        return Err(invalid!("stale fencing token {token}; current token is {}", election.token));
    }
    let mut state = committed.state.clone();
    state.elections.remove(&request.key);
    debug_assert_eq!(token, election.token);
    debug_assert!(!state.elections.contains_key(&request.key));
    let fact = molten_preserves_core::build::record("leader-resigned", vec![
        molten_preserves_core::build::string(&request.key),
        molten_preserves_core::build::string(&election.leader),
        molten_preserves_core::build::u64_value(token),
    ]);
    Ok(super::PreparedMutation::untokened(state, fact, &[
        ("stale-token-checked", "pass"),
        ("election-resign", "pass"),
    ]))
}

pub(super) fn prepare_barrier(
    committed: super::Committed<'_>,
    request: &crate::petition::ControlRequest,
) -> crate::denial::Result<super::PreparedMutation> {
    let participant = request.payload.as_ref().map_or_else(
        || Ok(request.client_session.clone()),
        |payload| super::body::simple_payload_text(payload, "participant"),
    )?;
    let mut state = committed.state.clone();
    let barrier = state.barriers.entry(request.key.clone()).or_insert_with(|| crate::committed::BarrierState {
        participants: alloc::collections::BTreeSet::new(),
        required: committed.manifest.barrier_parties,
        is_released: false,
    });
    let label = "coordination barrier participants";
    molten_preserves_core::bounded::ensure_count_at_most(
        barrier.participants.len().saturating_add(1),
        crate::vocab::MAX_COORDINATION_ITEMS,
        label,
    )?;
    barrier.participants.insert(participant);
    barrier.is_released =
        super::len_u64(barrier.participants.len(), "coordination set length overflow")? >= barrier.required;
    debug_assert!(!barrier.participants.is_empty());
    debug_assert!(barrier.required > 0);
    let fact = molten_preserves_core::build::record("barrier", vec![
        molten_preserves_core::build::string(&request.key),
        molten_preserves_core::build::string(crate::capture::barrier_status(if barrier.is_released {
            crate::capture::BarrierReleaseState::Released
        } else {
            crate::capture::BarrierReleaseState::Waiting
        })),
        molten_preserves_core::build::u64_value(barrier.required),
    ]);
    Ok(super::PreparedMutation::untokened(state, fact, &[("barrier-deterministic", "pass")]))
}

pub(super) fn prepare_registry_register(
    committed: super::Committed<'_>,
    request: &crate::petition::ControlRequest,
) -> crate::denial::Result<super::PreparedMutation> {
    let (endpoint_ref, evidence_ref) = super::body::payload_endpoint(request)?;
    let mut state = committed.state.clone();
    state.registry.insert(request.key.clone(), crate::committed::RegistryEntry {
        endpoint_ref: endpoint_ref.clone(),
        evidence_ref: evidence_ref.clone(),
    });
    let fact = molten_preserves_core::build::record("service-registered", vec![
        molten_preserves_core::build::string(&request.key),
        molten_preserves_core::build::string(&endpoint_ref),
        molten_preserves_core::build::string(&evidence_ref),
    ]);
    let checks = [("service-registry-pointer", "pass"), ("control-plane-pointer", "pass")];
    Ok(super::PreparedMutation::untokened(state, fact, &checks))
}

pub(super) fn prepare_registry_unregister(
    committed: super::Committed<'_>,
    request: &crate::petition::ControlRequest,
) -> crate::denial::Result<super::PreparedMutation> {
    let mut state = committed.state.clone();
    if state.registry.remove(&request.key).is_none() {
        return Err(crate::denial::ControlError::Denied("coordination registry entry missing"));
    }
    let fact =
        molten_preserves_core::build::record("service-unregistered", vec![molten_preserves_core::build::string(
            &request.key,
        )]);
    Ok(super::PreparedMutation::untokened(state, fact, &[("service-registry-pointer", "pass")]))
}

use super::*;

pub(super) struct SessionWithdrawalCheck<'a> {
    pub(super) authenticated_sender: &'a str,
    pub(super) namespace_id: &'a str,
    pub(super) origin_node: &'a str,
    pub(super) owner_session: &'a str,
    pub(super) now_tick: u64,
}

pub(super) fn expire_leases(
    replica: &mut ContinuityDataspaceReplica,
    now_tick: u64,
) -> Result<Vec<ContinuityRetractionOutcome>, ContinuityDataspaceError> {
    replica.advance_tick(now_tick)?;
    let expired_sessions: alloc::collections::BTreeSet<SessionKey> = replica
        .federated
        .assertions()
        .values()
        .filter(|a| a.lease_expires_tick <= now_tick)
        .filter_map(|a| {
            let (ns, session) = split_namespace_facet_id(&a.facet_id)?;
            Some((ns.to_string(), a.origin_node.clone(), session.to_string()))
        })
        .collect();
    let mut outcomes = Vec::with_capacity(expired_sessions.len());
    for (namespace_id, origin_node, owner_session) in expired_sessions {
        let facet_id = namespace_facet_id(&namespace_id, &owner_session);
        let report = replica
            .federated
            .apply_facet_cleanup(FacetCleanupInput::LeaseExpired {
                origin_node: origin_node.clone(),
                facet_id,
                now_tick,
            })
            .map_err(|err| ContinuityDataspaceError::FederatedFault(format!("{err}")))?;
        let key = (namespace_id.clone(), origin_node.clone(), owner_session.clone());
        let prior = replica.session_fences.get(&key).copied().unwrap_or_default();
        let fenced_epoch = report.fenced_through_generation.unwrap_or(prior.active_lease_epoch);
        let next_epoch = prior.fenced_through_lease_epoch.map_or(fenced_epoch, |p| p.max(fenced_epoch));
        replica.upsert_session_fence(key, ContinuitySessionFence {
            active_generation: prior.active_generation,
            fenced_through_generation: prior.fenced_through_generation,
            active_lease_epoch: prior.active_lease_epoch.max(next_epoch),
            fenced_through_lease_epoch: Some(next_epoch),
        })?;
        let receipt = build_retraction_receipt(RetractionReceiptInput {
            namespace_id: &namespace_id,
            origin_node: &origin_node,
            owner_session: &owner_session,
            trigger: ContinuityRetractionTrigger::LeaseExpiry,
            fenced_generation: prior.fenced_through_generation.unwrap_or(0),
            fenced_lease_epoch: next_epoch,
            retracted_assertion_refs: report.retracted_keys.into_iter().map(|k| k.value_ref).collect(),
            post_retraction_state_hash: replica.state_hash(),
        });
        outcomes.push(ContinuityRetractionOutcome {
            receipt,
            notifications: filter_namespace_notifications(&namespace_id, report.notifications),
        });
    }
    Ok(outcomes)
}

pub(super) fn apply_replicated_event(
    replica: &mut ContinuityDataspaceReplica,
    authenticated_sender: &str,
    event: &ContinuityReplicationEvent,
    now_tick: u64,
) -> Result<String, Box<ContinuityDenialReceipt>> {
    match event {
        ContinuityReplicationEvent::Assert(envelope) => {
            replica.admit_assertion(authenticated_sender, envelope, now_tick).map(|o| o.state_hash)
        }
        ContinuityReplicationEvent::OwnerDisconnect(input) => replica
            .retract_owner_disconnect(authenticated_sender, input, now_tick)
            .map(|o| o.receipt.post_retraction_state_hash)
            .map_err(|err| Box::new(denial_from_err(&input.namespace_id, authenticated_sender, err))),
        ContinuityReplicationEvent::GenerationRotation(input) => replica
            .retract_generation_rotation(authenticated_sender, input, now_tick)
            .map(|o| o.receipt.post_retraction_state_hash)
            .map_err(|err| Box::new(denial_from_err(&input.namespace_id, authenticated_sender, err))),
        ContinuityReplicationEvent::AuthorityLoss(input) => replica
            .retract_authority_loss(authenticated_sender, input, now_tick)
            .map(|o| o.receipt.post_retraction_state_hash)
            .map_err(|err| Box::new(denial_from_err(&input.namespace_id, authenticated_sender, err))),
    }
}

pub(super) fn authorize_session_retraction(
    replica: &ContinuityDataspaceReplica,
    auth: SessionWithdrawalCheck<'_>,
) -> Result<u64, ContinuityDataspaceError> {
    let Some(namespace) = replica.namespaces.get(auth.namespace_id) else {
        return Err(ContinuityDataspaceError::UnknownNamespace(auth.namespace_id.to_string()));
    };
    if namespace.authority_nodes.contains(auth.authenticated_sender)
        || has_active_revoke_grant(replica, auth.namespace_id, auth.authenticated_sender, auth.now_tick)
    {
        return Ok(namespace.active_generation);
    }
    let key = (auth.namespace_id.to_string(), auth.origin_node.to_string(), auth.owner_session.to_string());
    if auth.authenticated_sender == auth.origin_node && replica.grants.contains_key(&key) {
        return Ok(namespace.active_generation);
    }
    Err(ContinuityDataspaceError::UnauthorizedRetraction {
        authenticated_sender: auth.authenticated_sender.to_string(),
        namespace_id: auth.namespace_id.to_string(),
        detail: "sender is neither the owning peer session nor an admitted namespace authority".to_string(),
    })
}

pub(super) fn authorize_authority_revocation(
    replica: &ContinuityDataspaceReplica,
    authenticated_sender: &str,
    input: &ContinuityAuthorityLossInput,
    now_tick: u64,
) -> Result<u64, ContinuityDataspaceError> {
    let Some(namespace) = replica.namespaces.get(&input.namespace_id) else {
        return Err(ContinuityDataspaceError::UnknownNamespace(input.namespace_id.clone()));
    };
    if authenticated_sender != input.revoked_by_node {
        return Err(ContinuityDataspaceError::SpoofedOriginSender {
            authenticated_sender: authenticated_sender.to_string(),
            claimed_origin: input.revoked_by_node.clone(),
        });
    }
    if namespace.authority_nodes.contains(authenticated_sender)
        || has_active_revoke_grant(replica, &input.namespace_id, authenticated_sender, now_tick)
    {
        return Ok(namespace.active_generation);
    }
    let owner_key = (input.namespace_id.clone(), input.origin_node.clone(), input.owner_session.clone());
    if authenticated_sender == input.origin_node
        && replica.grants.get(&owner_key).is_some_and(|g| g.capability_id == input.capability_id)
    {
        return Ok(namespace.active_generation);
    }
    Err(ContinuityDataspaceError::UnauthorizedRetraction {
        authenticated_sender: authenticated_sender.to_string(),
        namespace_id: input.namespace_id.clone(),
        detail: "sender lacks revocation authority for target namespace and capability".to_string(),
    })
}

fn has_active_revoke_grant(
    replica: &ContinuityDataspaceReplica,
    namespace_id: &str,
    sender: &str,
    now_tick: u64,
) -> bool {
    replica.grants.values().any(|grant| {
        grant.namespace_id == namespace_id
            && grant.peer_node == sender
            && grant.can_revoke
            && grant.expires_tick > now_tick
    })
}

pub(super) fn validate_rotation_bounds(
    current_fence: u64,
    superseded_generation: u64,
    new_generation: u64,
) -> Result<(), ContinuityDataspaceError> {
    if new_generation <= superseded_generation {
        return Err(ContinuityDataspaceError::StaleGeneration {
            min_generation: superseded_generation.saturating_add(1),
            presented_generation: new_generation,
        });
    }
    check_bounded_fence_advance(current_fence, superseded_generation)?;
    check_bounded_fence_advance(superseded_generation, new_generation)
}

pub(super) fn check_bounded_fence_advance(
    current_fence: u64,
    presented_fence: u64,
) -> Result<(), ContinuityDataspaceError> {
    if presented_fence == u64::MAX {
        return Err(ContinuityDataspaceError::FenceJumpOutOfBounds {
            current_fence,
            presented_fence,
        });
    }
    let max_allowed = current_fence.saturating_add(1);
    if presented_fence > max_allowed {
        return Err(ContinuityDataspaceError::FenceJumpOutOfBounds {
            current_fence,
            presented_fence,
        });
    }
    Ok(())
}

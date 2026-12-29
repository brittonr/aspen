//! Lease-bound convergent retraction transitions and replicated event application (`#![no_std]`).

use alloc::collections::BTreeSet;

use super::machine::*;
use super::namespace::*;
use super::receipts::*;
use crate::federated::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Input for owner-disconnect convergent retraction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuityDisconnectInput {
    pub namespace_id: String,
    pub origin_node: String,
    pub owner_session: String,
    pub generation: u64,
}

/// Input for generation-rotation convergent retraction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuityGenerationRotationInput {
    pub namespace_id: String,
    pub origin_node: String,
    pub owner_session: String,
    pub superseded_generation: u64,
    pub new_generation: u64,
}

/// Input for authority-loss / mid-stream revocation convergent retraction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuityAuthorityLossInput {
    pub namespace_id: String,
    pub origin_node: String,
    pub owner_session: String,
    pub capability_id: String,
    pub revocation_epoch: u64,
    pub revoked_by_node: String,
    pub reason: String,
}

/// Outcome of a convergent retraction transition (receipt + observer retraction notifications).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuityRetractionOutcome {
    pub receipt: ContinuityRetractionReceipt,
    pub notifications: Vec<FederatedNotification>,
}

impl ContinuityDataspaceReplica {
    /// Deterministically retracts all assertions owned by `(namespace_id, origin_node,
    /// owner_session)` on owner disconnect and fences `<= generation`.
    // r[impl molten.remote_dataspace.lease_bound_convergent_retraction]
    pub fn retract_owner_disconnect(
        &mut self,
        input: &ContinuityDisconnectInput,
        now_tick: u64,
    ) -> Result<ContinuityRetractionOutcome, ContinuityDataspaceError> {
        self.advance_tick(now_tick)?;
        let facet_id = namespace_facet_id(&input.namespace_id, &input.owner_session);
        let key = (input.namespace_id.clone(), input.origin_node.clone(), input.owner_session.clone());
        let prior = self.session_fences.get(&key).copied().unwrap_or_default();
        let fence_epoch = prior.active_lease_epoch.max(input.generation);
        let report = self
            .federated
            .apply_facet_cleanup(FacetCleanupInput::Disconnect {
                origin_node: input.origin_node.clone(),
                facet_id,
                session_generation: fence_epoch,
            })
            .map_err(|err| ContinuityDataspaceError::FederatedFault(format!("{err}")))?;
        let next_gen = prior.fenced_through_generation.map_or(input.generation, |p| p.max(input.generation));
        let next_epoch = prior.fenced_through_lease_epoch.map_or(fence_epoch, |p| p.max(fence_epoch));
        self.session_fences.insert(key, ContinuitySessionFence {
            active_generation: prior.active_generation.max(next_gen),
            fenced_through_generation: Some(next_gen),
            active_lease_epoch: prior.active_lease_epoch.max(next_epoch),
            fenced_through_lease_epoch: Some(next_epoch),
        });
        let receipt = build_retraction_receipt(RetractionReceiptInput {
            namespace_id: &input.namespace_id,
            origin_node: &input.origin_node,
            owner_session: &input.owner_session,
            trigger: ContinuityRetractionTrigger::OwnerDisconnect,
            fenced_generation: next_gen,
            fenced_lease_epoch: next_epoch,
            retracted_assertion_refs: report.retracted_keys.into_iter().map(|k| k.value_ref).collect(),
            post_retraction_state_hash: self.state_hash(),
        });
        Ok(ContinuityRetractionOutcome {
            receipt,
            notifications: filter_namespace_notifications(&input.namespace_id, report.notifications),
        })
    }

    /// Deterministically retracts superseded assertions on generation rotation and fences
    /// `<= superseded_generation` while admitting `new_generation`.
    // r[impl molten.remote_dataspace.lease_bound_convergent_retraction]
    pub fn retract_generation_rotation(
        &mut self,
        input: &ContinuityGenerationRotationInput,
        now_tick: u64,
    ) -> Result<ContinuityRetractionOutcome, ContinuityDataspaceError> {
        self.advance_tick(now_tick)?;
        if input.new_generation <= input.superseded_generation {
            return Err(ContinuityDataspaceError::StaleGeneration {
                min_generation: input.superseded_generation.saturating_add(1),
                presented_generation: input.new_generation,
            });
        }
        let facet_id = namespace_facet_id(&input.namespace_id, &input.owner_session);
        let key = (input.namespace_id.clone(), input.origin_node.clone(), input.owner_session.clone());
        let prior = self.session_fences.get(&key).copied().unwrap_or_default();
        let fence_epoch = prior.active_lease_epoch.max(input.superseded_generation);
        let report = self
            .federated
            .apply_facet_cleanup(FacetCleanupInput::Disconnect {
                origin_node: input.origin_node.clone(),
                facet_id,
                session_generation: fence_epoch,
            })
            .map_err(|err| ContinuityDataspaceError::FederatedFault(format!("{err}")))?;
        let next_gen = prior
            .fenced_through_generation
            .map_or(input.superseded_generation, |p| p.max(input.superseded_generation));
        let next_epoch = prior.fenced_through_lease_epoch.map_or(fence_epoch, |p| p.max(fence_epoch));
        self.session_fences.insert(key, ContinuitySessionFence {
            active_generation: prior.active_generation.max(input.new_generation),
            fenced_through_generation: Some(next_gen),
            active_lease_epoch: prior.active_lease_epoch.max(next_epoch),
            fenced_through_lease_epoch: Some(next_epoch),
        });
        let receipt = build_retraction_receipt(RetractionReceiptInput {
            namespace_id: &input.namespace_id,
            origin_node: &input.origin_node,
            owner_session: &input.owner_session,
            trigger: ContinuityRetractionTrigger::GenerationRotation,
            fenced_generation: next_gen,
            fenced_lease_epoch: next_epoch,
            retracted_assertion_refs: report.retracted_keys.into_iter().map(|k| k.value_ref).collect(),
            post_retraction_state_hash: self.state_hash(),
        });
        Ok(ContinuityRetractionOutcome {
            receipt,
            notifications: filter_namespace_notifications(&input.namespace_id, report.notifications),
        })
    }

    /// Deterministically retracts assertions bound to a revoked capability or authority loss.
    // r[impl molten.remote_dataspace.lease_bound_convergent_retraction]
    pub fn retract_authority_loss(
        &mut self,
        input: &ContinuityAuthorityLossInput,
        now_tick: u64,
    ) -> Result<ContinuityRetractionOutcome, ContinuityDataspaceError> {
        self.advance_tick(now_tick)?;
        let facet_id = namespace_facet_id(&input.namespace_id, &input.owner_session);
        let report = self
            .federated
            .apply_facet_cleanup(FacetCleanupInput::AuthorityRevoked {
                origin_node: input.origin_node.clone(),
                facet_id,
                revocation_epoch: input.revocation_epoch,
                capability_id: Some(input.capability_id.clone()),
                revoked_by_node: input.revoked_by_node.clone(),
                revoked_at_tick: now_tick,
                reason: input.reason.clone(),
            })
            .map_err(|err| ContinuityDataspaceError::FederatedFault(format!("{err}")))?;
        self.revoked_capabilities.insert(input.capability_id.clone());
        let key = (input.namespace_id.clone(), input.origin_node.clone(), input.owner_session.clone());
        let prior = self.session_fences.get(&key).copied().unwrap_or_default();
        let next_gen =
            prior.fenced_through_generation.map_or(input.revocation_epoch, |p| p.max(input.revocation_epoch));
        let next_epoch =
            prior.fenced_through_lease_epoch.map_or(input.revocation_epoch, |p| p.max(input.revocation_epoch));
        self.session_fences.insert(key, ContinuitySessionFence {
            active_generation: prior.active_generation.max(next_gen),
            fenced_through_generation: Some(next_gen),
            active_lease_epoch: prior.active_lease_epoch.max(next_epoch),
            fenced_through_lease_epoch: Some(next_epoch),
        });
        let receipt = build_retraction_receipt(RetractionReceiptInput {
            namespace_id: &input.namespace_id,
            origin_node: &input.origin_node,
            owner_session: &input.owner_session,
            trigger: ContinuityRetractionTrigger::AuthorityLoss,
            fenced_generation: next_gen,
            fenced_lease_epoch: next_epoch,
            retracted_assertion_refs: report.retracted_keys.into_iter().map(|k| k.value_ref).collect(),
            post_retraction_state_hash: self.state_hash(),
        });
        Ok(ContinuityRetractionOutcome {
            receipt,
            notifications: filter_namespace_notifications(&input.namespace_id, report.notifications),
        })
    }

    /// Deterministically expires every lease whose `lease_expires_tick <= now_tick` using injected
    /// logical time and emits canonical retraction boundary receipts per affected owner session.
    // r[impl molten.remote_dataspace.lease_bound_convergent_retraction]
    pub fn expire_leases(
        &mut self,
        now_tick: u64,
    ) -> Result<Vec<ContinuityRetractionOutcome>, ContinuityDataspaceError> {
        self.advance_tick(now_tick)?;
        let expired_sessions: BTreeSet<SessionKey> = self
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
            let report = self
                .federated
                .apply_facet_cleanup(FacetCleanupInput::LeaseExpired {
                    origin_node: origin_node.clone(),
                    facet_id,
                    now_tick,
                })
                .map_err(|err| ContinuityDataspaceError::FederatedFault(format!("{err}")))?;
            let key = (namespace_id.clone(), origin_node.clone(), owner_session.clone());
            let prior = self.session_fences.get(&key).copied().unwrap_or_default();
            let fenced_epoch = report.fenced_through_generation.unwrap_or(prior.active_lease_epoch);
            let next_epoch = prior.fenced_through_lease_epoch.map_or(fenced_epoch, |p| p.max(fenced_epoch));
            self.session_fences.insert(key, ContinuitySessionFence {
                active_generation: prior.active_generation,
                fenced_through_generation: prior.fenced_through_generation,
                active_lease_epoch: prior.active_lease_epoch.max(next_epoch),
                fenced_through_lease_epoch: Some(next_epoch),
            });
            let receipt = build_retraction_receipt(RetractionReceiptInput {
                namespace_id: &namespace_id,
                origin_node: &origin_node,
                owner_session: &owner_session,
                trigger: ContinuityRetractionTrigger::LeaseExpiry,
                fenced_generation: prior.fenced_through_generation.unwrap_or(0),
                fenced_lease_epoch: next_epoch,
                retracted_assertion_refs: report.retracted_keys.into_iter().map(|k| k.value_ref).collect(),
                post_retraction_state_hash: self.state_hash(),
            });
            outcomes.push(ContinuityRetractionOutcome {
                receipt,
                notifications: filter_namespace_notifications(&namespace_id, report.notifications),
            });
        }
        Ok(outcomes)
    }

    /// Applies one replicated Continuity event deterministically (shared by live and simulated
    /// `IrohPeerMesh` transport adapters).
    pub fn apply_replicated_event(
        &mut self,
        event: &ContinuityReplicationEvent,
        now_tick: u64,
    ) -> Result<String, Box<ContinuityDenialReceipt>> {
        match event {
            ContinuityReplicationEvent::Assert(envelope) => {
                self.admit_assertion(envelope, now_tick).map(|o| o.state_hash)
            }
            ContinuityReplicationEvent::OwnerDisconnect(input) => self
                .retract_owner_disconnect(input, now_tick)
                .map(|o| o.receipt.post_retraction_state_hash)
                .map_err(|err| Box::new(denial_from_err(&input.namespace_id, &input.origin_node, err))),
            ContinuityReplicationEvent::GenerationRotation(input) => self
                .retract_generation_rotation(input, now_tick)
                .map(|o| o.receipt.post_retraction_state_hash)
                .map_err(|err| Box::new(denial_from_err(&input.namespace_id, &input.origin_node, err))),
            ContinuityReplicationEvent::AuthorityLoss(input) => self
                .retract_authority_loss(input, now_tick)
                .map(|o| o.receipt.post_retraction_state_hash)
                .map_err(|err| Box::new(denial_from_err(&input.namespace_id, &input.origin_node, err))),
        }
    }
}

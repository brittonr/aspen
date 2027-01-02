//! Authenticated, fence-bounded lease-bound convergent retraction transitions (`#![no_std]`).

use super::machine::*;
use super::receipts::*;
use super::scope::*;
use crate::federated::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

mod auth;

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

impl ContinuityReplica {
    /// Deterministically retracts all assertions owned by `(namespace_id, origin_node,
    /// owner_session)` on owner disconnect after authorizing `authenticated_sender` and bounding
    /// `input.generation` against the current active fence.
    // r[impl molten.remote_dataspace.lease_bound_convergent_retraction]
    pub fn retract_owner_disconnect(
        &mut self,
        authenticated_sender: &str,
        input: &ContinuityDisconnectInput,
        now_tick: u64,
    ) -> Result<ContinuityRetractionOutcome, ContinuityError> {
        self.advance_tick(now_tick)?;
        let ns_gen = auth::authorize_session_retraction(self, auth::SessionWithdrawalCheck {
            authenticated_sender,
            namespace_id: &input.namespace_id,
            origin_node: &input.origin_node,
            owner_session: &input.owner_session,
            now_tick,
        })?;
        let key = (input.namespace_id.clone(), input.origin_node.clone(), input.owner_session.clone());
        let prior = self.session_fences.get(&key).copied().unwrap_or_default();
        let current_fence = prior.active_generation.max(ns_gen);
        auth::check_bounded_fence_advance(auth::FenceAdvance {
            current_fence,
            presented_fence: input.generation,
        })?;
        self.ensure_session_fence_capacity(&key)?;

        let facet_id = namespace_facet_id(NamespaceSession {
            namespace_id: &input.namespace_id,
            owner_session: &input.owner_session,
        });
        let fence_epoch = prior.active_lease_epoch.max(input.generation);
        let report = self
            .federated
            .apply_facet_cleanup(FacetCleanupInput::Disconnect {
                origin_node: input.origin_node.clone(),
                facet_id,
                session_generation: fence_epoch,
            })
            .map_err(|err| ContinuityError::FederatedFault(format!("{err}")))?;
        let next_gen = prior.fenced_through_generation.map_or(input.generation, |p| p.max(input.generation));
        let next_epoch = prior.fenced_through_lease_epoch.map_or(fence_epoch, |p| p.max(fence_epoch));
        self.upsert_session_fence(key, ContinuitySessionFence {
            active_generation: prior.active_generation.max(next_gen),
            fenced_through_generation: Some(next_gen),
            active_lease_epoch: prior.active_lease_epoch.max(next_epoch),
            fenced_through_lease_epoch: Some(next_epoch),
        })?;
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
        debug_assert_eq!(self.logical_tick, now_tick);
        debug_assert!(next_gen >= input.generation);
        Ok(ContinuityRetractionOutcome {
            receipt,
            notifications: filter_namespace_notifications(&input.namespace_id, report.notifications),
        })
    }

    /// Deterministically retracts superseded assertions on generation rotation after authorizing
    /// `authenticated_sender` and enforcing single-step bounded generation advance.
    // r[impl molten.remote_dataspace.lease_bound_convergent_retraction]
    pub fn retract_generation_rotation(
        &mut self,
        authenticated_sender: &str,
        input: &ContinuityGenerationRotationInput,
        now_tick: u64,
    ) -> Result<ContinuityRetractionOutcome, ContinuityError> {
        self.advance_tick(now_tick)?;
        let ns_gen = auth::authorize_session_retraction(self, auth::SessionWithdrawalCheck {
            authenticated_sender,
            namespace_id: &input.namespace_id,
            origin_node: &input.origin_node,
            owner_session: &input.owner_session,
            now_tick,
        })?;
        let key = (input.namespace_id.clone(), input.origin_node.clone(), input.owner_session.clone());
        let prior = self.session_fences.get(&key).copied().unwrap_or_default();
        auth::validate_rotation_bounds(auth::RotationBounds {
            current_fence: prior.active_generation.max(ns_gen),
            superseded_generation: input.superseded_generation,
            new_generation: input.new_generation,
        })?;
        self.ensure_session_fence_capacity(&key)?;

        let fence_epoch = prior.active_lease_epoch.max(input.superseded_generation);
        let report = self
            .federated
            .apply_facet_cleanup(FacetCleanupInput::Disconnect {
                origin_node: input.origin_node.clone(),
                facet_id: namespace_facet_id(NamespaceSession {
                    namespace_id: &input.namespace_id,
                    owner_session: &input.owner_session,
                }),
                session_generation: fence_epoch,
            })
            .map_err(|err| ContinuityError::FederatedFault(format!("{err}")))?;
        let next_gen = prior
            .fenced_through_generation
            .map_or(input.superseded_generation, |p| p.max(input.superseded_generation));
        let next_epoch = prior.fenced_through_lease_epoch.map_or(fence_epoch, |p| p.max(fence_epoch));
        self.upsert_session_fence(key, ContinuitySessionFence {
            active_generation: prior.active_generation.max(input.new_generation),
            fenced_through_generation: Some(next_gen),
            active_lease_epoch: prior.active_lease_epoch.max(next_epoch),
            fenced_through_lease_epoch: Some(next_epoch),
        })?;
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
        debug_assert_eq!(self.logical_tick, now_tick);
        debug_assert!(input.new_generation > input.superseded_generation);
        Ok(ContinuityRetractionOutcome {
            receipt,
            notifications: filter_namespace_notifications(&input.namespace_id, report.notifications),
        })
    }

    /// Deterministically retracts assertions bound to a revoked capability after verifying
    /// `authenticated_sender` holds revocation authority and bounding `revocation_epoch`.
    // r[impl molten.remote_dataspace.lease_bound_convergent_retraction]
    pub fn retract_authority_loss(
        &mut self,
        authenticated_sender: &str,
        input: &ContinuityAuthorityLossInput,
        now_tick: u64,
    ) -> Result<ContinuityRetractionOutcome, ContinuityError> {
        self.advance_tick(now_tick)?;
        let ns_gen = auth::authorize_authority_revocation(self, authenticated_sender, input, now_tick)?;
        let key = (input.namespace_id.clone(), input.origin_node.clone(), input.owner_session.clone());
        let prior = self.session_fences.get(&key).copied().unwrap_or_default();
        let current_fence = prior.active_generation.max(prior.active_lease_epoch).max(ns_gen);
        auth::check_bounded_fence_advance(auth::FenceAdvance {
            current_fence,
            presented_fence: input.revocation_epoch,
        })?;
        self.ensure_session_fence_capacity(&key)?;
        self.prepare_revoked_capability_slot(&input.capability_id, now_tick)?;

        let facet_id = namespace_facet_id(NamespaceSession {
            namespace_id: &input.namespace_id,
            owner_session: &input.owner_session,
        });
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
            .map_err(|err| ContinuityError::FederatedFault(format!("{err}")))?;
        self.grants.retain(|_, grant| grant.capability_id != input.capability_id);
        self.insert_revoked_capability(input.capability_id.clone())?;
        let next_gen =
            prior.fenced_through_generation.map_or(input.revocation_epoch, |p| p.max(input.revocation_epoch));
        let next_epoch =
            prior.fenced_through_lease_epoch.map_or(input.revocation_epoch, |p| p.max(input.revocation_epoch));
        self.upsert_session_fence(key, ContinuitySessionFence {
            active_generation: prior.active_generation.max(next_gen),
            fenced_through_generation: Some(next_gen),
            active_lease_epoch: prior.active_lease_epoch.max(next_epoch),
            fenced_through_lease_epoch: Some(next_epoch),
        })?;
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
        debug_assert_eq!(self.logical_tick, now_tick);
        debug_assert!(self.revoked_capabilities.contains(&input.capability_id));
        Ok(ContinuityRetractionOutcome {
            receipt,
            notifications: filter_namespace_notifications(&input.namespace_id, report.notifications),
        })
    }

    /// Deterministically expires every lease whose `lease_expires_tick <= now_tick` using injected
    /// logical time and emits canonical retraction boundary receipts per affected owner session.
    // r[impl molten.remote_dataspace.lease_bound_convergent_retraction]
    pub fn expire_leases(&mut self, now_tick: u64) -> Result<Vec<ContinuityRetractionOutcome>, ContinuityError> {
        auth::expire_leases(self, now_tick)
    }

    /// Applies one replicated Continuity event deterministically under transport-authenticated
    /// `authenticated_sender` (shared by live and simulated `IrohPeerMesh` transport adapters).
    pub fn apply_replicated_event(
        &mut self,
        authenticated_sender: &str,
        event: &ContinuityReplicationEvent,
        now_tick: u64,
    ) -> Result<String, Box<ContinuityDenialReceipt>> {
        auth::apply_replicated_event(self, authenticated_sender, event, now_tick)
    }
}

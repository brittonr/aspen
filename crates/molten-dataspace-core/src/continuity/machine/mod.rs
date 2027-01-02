//! Pure `#![no_std]` Continuity dataspace replica: transport-authenticated admission,
//! namespace-isolated observers, `onix.mesh.lens.v1` queries, bounded state, and canonical hashing.

use super::receipts::*;
use super::retract::*;
use super::scope::*;
use crate::federated::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

mod helpers;
mod ops;

pub(super) type SessionKey = (String, String, String);

/// Monotonic generation and lease-epoch fence for one `(namespace_id, origin_node, owner_session)`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ContinuitySessionFence {
    pub active_generation: u64,
    pub fenced_through_generation: Option<u64>,
    pub active_lease_epoch: u64,
    pub fenced_through_lease_epoch: Option<u64>,
}

impl ContinuitySessionFence {
    pub const fn is_generation_stale(&self, generation: u64) -> bool {
        if let Some(fenced) = self.fenced_through_generation
            && generation <= fenced
        {
            return true;
        }
        generation < self.active_generation
    }

    pub const fn min_generation(&self) -> u64 {
        let fenced_min = match self.fenced_through_generation {
            Some(epoch) => epoch.saturating_add(1),
            None => 0,
        };
        if fenced_min > self.active_generation {
            fenced_min
        } else {
            self.active_generation
        }
    }

    pub const fn is_lease_epoch_stale(&self, lease_epoch: u64) -> bool {
        if let Some(fenced) = self.fenced_through_lease_epoch
            && lease_epoch <= fenced
        {
            return true;
        }
        lease_epoch < self.active_lease_epoch
    }

    pub const fn min_lease_epoch(&self) -> u64 {
        let fenced_min = match self.fenced_through_lease_epoch {
            Some(epoch) => epoch.saturating_add(1),
            None => 0,
        };
        if fenced_min > self.active_lease_epoch {
            fenced_min
        } else {
            self.active_lease_epoch
        }
    }
}

/// Input for registering a namespace-scoped observer or executing a bounded `onix.mesh.lens.v1`
/// query.
#[derive(Debug, Clone, Copy)]
pub struct ContinuityQueryInput<'a> {
    pub peer_node: &'a str,
    pub owner_session: &'a str,
    pub namespace_id: &'a str,
    pub pattern_bytes: &'a [u8],
    pub now_tick: u64,
}

/// Successful admission outcome for one Continuity assertion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuityAdmitOutcome {
    pub assertion_ref: String,
    pub kind: ContinuityAssertionKind,
    pub notifications: Vec<FederatedNotification>,
    pub state_hash: String,
}

/// Replicable Continuity event exchanged over `onix.mesh.continuity.dataspace.v1` in live or
/// simulated `IrohPeerMesh` transport.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ContinuityReplicationEvent {
    Assert(ContinuityAssertionEnvelope),
    OwnerDisconnect(ContinuityDisconnectInput),
    GenerationRotation(ContinuityGenerationRotationInput),
    AuthorityLoss(ContinuityAuthorityLossInput),
}

/// Pure `#![no_std]` Continuity dataspace replica enforcing transport-authenticated sender
/// binding, namespace isolation, schema-ref allowlists, bounded grants/fences, injected logical
/// time, and lease-bound convergent retraction.
// r[impl molten.remote_dataspace.continuity_namespaces]
// r[impl molten.remote_dataspace.lease_bound_convergent_retraction]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContinuityReplica {
    pub(super) logical_tick: u64,
    pub(super) namespaces: alloc::collections::BTreeMap<String, ContinuityNamespaceDescriptor>,
    pub(super) grants: alloc::collections::BTreeMap<SessionKey, ContinuityPeerGrant>,
    pub(super) session_fences: alloc::collections::BTreeMap<SessionKey, ContinuitySessionFence>,
    pub(super) revoked_capabilities: alloc::collections::BTreeSet<String>,
    pub(super) federated: FederatedState,
}

/// Session key coordinates for querying a Continuity replica's session fence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionFenceQuery<'a> {
    pub namespace_id: &'a str,
    pub origin_node: &'a str,
    pub owner_session: &'a str,
}

impl ContinuityReplica {
    pub fn new() -> Self {
        Self::default()
    }

    pub const fn logical_tick(&self) -> u64 {
        self.logical_tick
    }

    pub fn session_fence(&self, query: SessionFenceQuery<'_>) -> Option<ContinuitySessionFence> {
        self.session_fences
            .get(&(query.namespace_id.to_string(), query.origin_node.to_string(), query.owner_session.to_string()))
            .copied()
    }

    /// Admits a workload-neutral Continuity namespace descriptor.
    pub fn admit_namespace(&mut self, descriptor: ContinuityNamespaceDescriptor) -> Result<(), ContinuityError> {
        validate_namespace_descriptor(&descriptor)?;
        if !self.namespaces.contains_key(&descriptor.namespace_id) && self.namespaces.len() >= MAX_CONTINUITY_NAMESPACES
        {
            return Err(ContinuityError::CapacityExceeded("namespaces"));
        }
        self.namespaces.insert(descriptor.namespace_id.clone(), descriptor);
        Ok(())
    }

    /// Admits an explicit per-peer namespace capability grant with finite bounded TTL and
    /// explicit collection capacity ceiling.
    pub fn admit_peer_grant(&mut self, grant: ContinuityPeerGrant, now_tick: u64) -> Result<(), ContinuityError> {
        self.advance_tick(now_tick)?;
        check_continuity_token(molten_preserves_core::view::FieldLabel("peer_node"), &grant.peer_node)?;
        check_continuity_token(molten_preserves_core::view::FieldLabel("owner_session"), &grant.owner_session)?;
        check_continuity_token(molten_preserves_core::view::FieldLabel("namespace_id"), &grant.namespace_id)?;
        check_continuity_token(molten_preserves_core::view::FieldLabel("capability_id"), &grant.capability_id)?;
        if !self.namespaces.contains_key(&grant.namespace_id) {
            return Err(ContinuityError::UnknownNamespace(grant.namespace_id));
        }
        if self.revoked_capabilities.contains(&grant.capability_id) {
            return Err(ContinuityError::CapabilityRevoked {
                capability_id: grant.capability_id,
            });
        }
        if grant.expires_tick <= now_tick {
            return Err(ContinuityError::InvalidGrantTtl {
                ttl_ticks: 0,
                max_ticks: MAX_CONTINUITY_GRANT_TTL_TICKS,
            });
        }
        let ttl = grant.expires_tick.saturating_sub(now_tick);
        if ttl > MAX_CONTINUITY_GRANT_TTL_TICKS {
            return Err(ContinuityError::InvalidGrantTtl {
                ttl_ticks: ttl,
                max_ticks: MAX_CONTINUITY_GRANT_TTL_TICKS,
            });
        }
        let key = (grant.namespace_id.clone(), grant.peer_node.clone(), grant.owner_session.clone());
        if !self.grants.contains_key(&key) && self.grants.len() >= MAX_CONTINUITY_GRANTS {
            return Err(ContinuityError::CapacityExceeded("grants"));
        }
        self.grants.insert(key, grant);
        debug_assert!(ttl <= MAX_CONTINUITY_GRANT_TTL_TICKS);
        debug_assert!(self.grants.len() <= MAX_CONTINUITY_GRANTS);
        Ok(())
    }

    /// Admits one lease-fenced Continuity assertion at injected logical time `now_tick`, strictly
    /// binding `envelope.origin_node` to the transport-authenticated `authenticated_sender`.
    pub fn admit_assertion(
        &mut self,
        authenticated_sender: &str,
        envelope: &ContinuityAssertionEnvelope,
        now_tick: u64,
    ) -> Result<ContinuityAdmitOutcome, Box<ContinuityDenialReceipt>> {
        let denial_ctx = DenialContext {
            namespace_id: &envelope.namespace_id,
            origin_node: authenticated_sender,
        };
        let validated = self
            .validate_assertion_admission(authenticated_sender, envelope, now_tick)
            .map_err(|err| Box::new(denial_from_err(denial_ctx, err)))?;
        let key = (envelope.namespace_id.clone(), envelope.origin_node.clone(), envelope.owner_session.clone());
        let assertion = FederatedAssertion {
            origin_node: envelope.origin_node.clone(),
            facet_id: namespace_facet_id(NamespaceSession {
                namespace_id: &envelope.namespace_id,
                owner_session: &envelope.owner_session,
            }),
            lease_epoch: envelope.lease_epoch,
            lease_expires_tick: envelope.lease_expires_tick,
            capability_id: Some(envelope.capability_id.clone()),
            value: validated.value.clone(),
        };
        let notifications = self
            .federated
            .apply_assert(assertion)
            .map_err(|err| Box::new(denial_from_err(denial_ctx, ContinuityError::FederatedFault(format!("{err}")))))?;
        self.record_active_session_fence(key, envelope);
        debug_assert_eq!(authenticated_sender, envelope.origin_node);
        debug_assert!(!validated.value.value_ref().is_empty());
        Ok(ContinuityAdmitOutcome {
            assertion_ref: validated.value.value_ref().to_string(),
            kind: validated.kind,
            notifications: filter_namespace_notifications(&envelope.namespace_id, notifications),
            state_hash: self.state_hash(),
        })
    }
}

pub(super) use self::helpers::*;

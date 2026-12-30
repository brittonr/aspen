//! Pure `#![no_std]` Continuity dataspace replica: transport-authenticated admission,
//! namespace-isolated observers, `onix.mesh.lens.v1` queries, bounded state, and canonical hashing.

use super::namespace::*;
use super::receipts::*;
use super::retract::*;
use crate::federated::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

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
pub struct ContinuityDataspaceReplica {
    pub(super) logical_tick: u64,
    pub(super) namespaces: alloc::collections::BTreeMap<String, ContinuityNamespaceDescriptor>,
    pub(super) grants: alloc::collections::BTreeMap<SessionKey, ContinuityPeerGrant>,
    pub(super) session_fences: alloc::collections::BTreeMap<SessionKey, ContinuitySessionFence>,
    pub(super) revoked_capabilities: alloc::collections::BTreeSet<String>,
    pub(super) federated: FederatedDataspaceState,
}

impl ContinuityDataspaceReplica {
    pub fn new() -> Self {
        Self::default()
    }

    pub const fn logical_tick(&self) -> u64 {
        self.logical_tick
    }

    pub fn session_fence(
        &self,
        namespace_id: &str,
        origin_node: &str,
        owner_session: &str,
    ) -> Option<ContinuitySessionFence> {
        self.session_fences
            .get(&(namespace_id.to_string(), origin_node.to_string(), owner_session.to_string()))
            .copied()
    }

    /// Admits a workload-neutral Continuity namespace descriptor.
    pub fn admit_namespace(
        &mut self,
        descriptor: ContinuityNamespaceDescriptor,
    ) -> Result<(), ContinuityDataspaceError> {
        validate_namespace_descriptor(&descriptor)?;
        if !self.namespaces.contains_key(&descriptor.namespace_id) && self.namespaces.len() >= MAX_CONTINUITY_NAMESPACES
        {
            return Err(ContinuityDataspaceError::CapacityExceeded("namespaces"));
        }
        self.namespaces.insert(descriptor.namespace_id.clone(), descriptor);
        Ok(())
    }

    /// Admits an explicit per-peer namespace capability grant with finite bounded TTL and
    /// explicit collection capacity ceiling.
    pub fn admit_peer_grant(
        &mut self,
        grant: ContinuityPeerGrant,
        now_tick: u64,
    ) -> Result<(), ContinuityDataspaceError> {
        self.advance_tick(now_tick)?;
        check_continuity_token("peer_node", &grant.peer_node)?;
        check_continuity_token("owner_session", &grant.owner_session)?;
        check_continuity_token("namespace_id", &grant.namespace_id)?;
        check_continuity_token("capability_id", &grant.capability_id)?;
        if !self.namespaces.contains_key(&grant.namespace_id) {
            return Err(ContinuityDataspaceError::UnknownNamespace(grant.namespace_id));
        }
        if self.revoked_capabilities.contains(&grant.capability_id) {
            return Err(ContinuityDataspaceError::CapabilityRevoked {
                capability_id: grant.capability_id,
            });
        }
        if grant.expires_tick <= now_tick {
            return Err(ContinuityDataspaceError::InvalidGrantTtl {
                ttl_ticks: 0,
                max_ticks: MAX_CONTINUITY_GRANT_TTL_TICKS,
            });
        }
        let ttl = grant.expires_tick.saturating_sub(now_tick);
        if ttl > MAX_CONTINUITY_GRANT_TTL_TICKS {
            return Err(ContinuityDataspaceError::InvalidGrantTtl {
                ttl_ticks: ttl,
                max_ticks: MAX_CONTINUITY_GRANT_TTL_TICKS,
            });
        }
        let key = (grant.namespace_id.clone(), grant.peer_node.clone(), grant.owner_session.clone());
        if !self.grants.contains_key(&key) && self.grants.len() >= MAX_CONTINUITY_GRANTS {
            return Err(ContinuityDataspaceError::CapacityExceeded("grants"));
        }
        self.grants.insert(key, grant);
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
        let validated = self
            .validate_assertion_admission(authenticated_sender, envelope, now_tick)
            .map_err(|err| Box::new(denial_from_err(&envelope.namespace_id, authenticated_sender, err)))?;
        let key = (envelope.namespace_id.clone(), envelope.origin_node.clone(), envelope.owner_session.clone());
        let assertion = FederatedAssertion {
            origin_node: envelope.origin_node.clone(),
            facet_id: namespace_facet_id(&envelope.namespace_id, &envelope.owner_session),
            lease_epoch: envelope.lease_epoch,
            lease_expires_tick: envelope.lease_expires_tick,
            capability_id: Some(envelope.capability_id.clone()),
            value: validated.value.clone(),
        };
        let notifications = self.federated.apply_assert(assertion).map_err(|err| {
            Box::new(denial_from_err(
                &envelope.namespace_id,
                authenticated_sender,
                ContinuityDataspaceError::FederatedFault(format!("{err}")),
            ))
        })?;
        self.record_active_session_fence(key, envelope);
        Ok(ContinuityAdmitOutcome {
            assertion_ref: validated.value.value_ref().to_string(),
            kind: validated.kind,
            notifications: filter_namespace_notifications(&envelope.namespace_id, notifications),
            state_hash: self.state_hash(),
        })
    }

    fn validate_assertion_admission(
        &mut self,
        authenticated_sender: &str,
        envelope: &ContinuityAssertionEnvelope,
        now_tick: u64,
    ) -> Result<ValidatedContinuityAssertion, ContinuityDataspaceError> {
        if authenticated_sender != envelope.origin_node {
            return Err(ContinuityDataspaceError::SpoofedOriginSender {
                authenticated_sender: authenticated_sender.to_string(),
                claimed_origin: envelope.origin_node.clone(),
            });
        }
        self.advance_tick(now_tick)?;
        if self.revoked_capabilities.contains(&envelope.capability_id) {
            return Err(ContinuityDataspaceError::CapabilityRevoked {
                capability_id: envelope.capability_id.clone(),
            });
        }
        let (namespace, grant) = self.lookup_assert_scope(envelope)?;
        self.check_assertion_fences(&namespace, &grant, envelope, now_tick)?;
        let key = (envelope.namespace_id.clone(), envelope.origin_node.clone(), envelope.owner_session.clone());
        self.ensure_session_fence_capacity(&key)?;
        validate_continuity_payload(&namespace, &grant, &envelope.schema_ref, &envelope.packed_bytes)
    }

    /// Registers a bounded Continuity observer restricted strictly to `input.namespace_id`.
    pub fn subscribe_namespace(
        &mut self,
        input: ContinuityQueryInput<'_>,
    ) -> Result<Vec<FederatedNotification>, Box<ContinuityDenialReceipt>> {
        let (pattern_val, _parsed) = self.prepare_query(input, false)?;
        let observer = FederatedObserver {
            observer_node: input.peer_node.to_string(),
            facet_id: namespace_facet_id(input.namespace_id, input.owner_session),
            pattern: pattern_val,
        };
        let notifications = self.federated.apply_observe(observer).map_err(|err| {
            Box::new(denial_from_err(
                input.namespace_id,
                input.peer_node,
                ContinuityDataspaceError::FederatedFault(format!("{err}")),
            ))
        })?;
        Ok(filter_namespace_notifications(input.namespace_id, notifications))
    }

    /// Executes a bounded read-only `onix.mesh.lens.v1` query isolated to `input.namespace_id`.
    pub fn query_lens(
        &mut self,
        input: ContinuityQueryInput<'_>,
    ) -> Result<Vec<crate::datum::RuntimeValue>, Box<ContinuityDenialReceipt>> {
        let (_pattern_val, parsed) = self.prepare_query(input, true)?;
        let ns_prefix = format!("{}::", input.namespace_id);
        let mut results = Vec::with_capacity(self.federated.assertions().len().min(MAX_FEDERATED_ASSERTIONS));
        for assertion in self.federated.assertions().values() {
            if assertion.facet_id.starts_with(&ns_prefix)
                && assertion.lease_expires_tick > input.now_tick
                && matches!(parsed.matches_value(&assertion.value), Ok((true, _)))
            {
                if results.len() >= MAX_FEDERATED_ASSERTIONS {
                    return Err(Box::new(denial_from_err(
                        input.namespace_id,
                        input.peer_node,
                        ContinuityDataspaceError::FederatedFault(String::from("lens query result bound exceeded")),
                    )));
                }
                results.push(assertion.value.clone());
            }
        }
        results.sort();
        results.dedup();
        Ok(results)
    }

    /// Returns the number of active live assertions in `namespace_id`.
    pub fn active_assertion_count(&self, namespace_id: &str) -> u64 {
        let prefix = format!("{namespace_id}::");
        self.federated.assertions().values().filter(|a| a.facet_id.starts_with(&prefix)).count() as u64
    }

    /// Computes a deterministic canonical `blake3:` digest over active assertions, session fences,
    /// and revoked capabilities for multi-replica convergence verification.
    pub fn state_hash(&self) -> String {
        let assertions = self
            .federated
            .assertions()
            .values()
            .map(|a| {
                molten_preserves_core::build::record("assertion", vec![
                    molten_preserves_core::build::string(&a.origin_node),
                    molten_preserves_core::build::string(&a.facet_id),
                    molten_preserves_core::build::u64_value(a.lease_epoch),
                    molten_preserves_core::build::u64_value(a.lease_expires_tick),
                    molten_preserves_core::build::string(a.value.value_ref()),
                ])
            })
            .collect();
        let fences = self
            .session_fences
            .iter()
            .map(|((ns, node, sess), fence)| {
                molten_preserves_core::build::record("fence", vec![
                    molten_preserves_core::build::string(ns),
                    molten_preserves_core::build::string(node),
                    molten_preserves_core::build::string(sess),
                    molten_preserves_core::build::u64_value(fence.active_generation),
                    molten_preserves_core::build::u64_value(fence.fenced_through_generation.unwrap_or(0)),
                    molten_preserves_core::build::u64_value(fence.active_lease_epoch),
                    molten_preserves_core::build::u64_value(fence.fenced_through_lease_epoch.unwrap_or(0)),
                ])
            })
            .collect();
        let revoked = self.revoked_capabilities.iter().map(molten_preserves_core::build::string).collect();
        let state_value = molten_preserves_core::build::record("continuity-dataspace-state-v1", vec![
            molten_preserves_core::build::sequence(assertions),
            molten_preserves_core::build::sequence(fences),
            molten_preserves_core::build::sequence(revoked),
        ]);
        molten_preserves_core::identity::ContentRef::of_value(&state_value).into_string()
    }

    pub(super) fn advance_tick(&mut self, now_tick: u64) -> Result<(), ContinuityDataspaceError> {
        if now_tick < self.logical_tick {
            return Err(ContinuityDataspaceError::TickRegression {
                current_tick: self.logical_tick,
                presented_tick: now_tick,
            });
        }
        self.logical_tick = now_tick;
        Ok(())
    }

    pub(super) fn ensure_session_fence_capacity(&self, key: &SessionKey) -> Result<(), ContinuityDataspaceError> {
        if !self.session_fences.contains_key(key) && self.session_fences.len() >= MAX_CONTINUITY_SESSION_FENCES {
            return Err(ContinuityDataspaceError::CapacityExceeded("session_fences"));
        }
        Ok(())
    }

    pub(super) fn upsert_session_fence(
        &mut self,
        key: SessionKey,
        fence: ContinuitySessionFence,
    ) -> Result<(), ContinuityDataspaceError> {
        self.ensure_session_fence_capacity(&key)?;
        self.session_fences.insert(key, fence);
        Ok(())
    }

    pub(super) fn prepare_revoked_capability_slot(
        &mut self,
        capability_id: &str,
        now_tick: u64,
    ) -> Result<(), ContinuityDataspaceError> {
        if self.revoked_capabilities.contains(capability_id) {
            return Ok(());
        }
        if self.revoked_capabilities.len() >= MAX_CONTINUITY_REVOKED_CAPABILITIES {
            let live_grant_caps: alloc::collections::BTreeSet<String> = self
                .grants
                .values()
                .filter(|g| g.expires_tick > now_tick)
                .map(|g| g.capability_id.clone())
                .collect();
            self.revoked_capabilities.retain(|cap| live_grant_caps.contains(cap));
        }
        if self.revoked_capabilities.len() >= MAX_CONTINUITY_REVOKED_CAPABILITIES {
            return Err(ContinuityDataspaceError::CapacityExceeded("revoked_capabilities"));
        }
        Ok(())
    }

    pub(super) fn insert_revoked_capability(&mut self, capability_id: String) -> Result<(), ContinuityDataspaceError> {
        if !self.revoked_capabilities.contains(&capability_id)
            && self.revoked_capabilities.len() >= MAX_CONTINUITY_REVOKED_CAPABILITIES
        {
            return Err(ContinuityDataspaceError::CapacityExceeded("revoked_capabilities"));
        }
        self.revoked_capabilities.insert(capability_id);
        Ok(())
    }

    fn lookup_assert_scope(
        &self,
        envelope: &ContinuityAssertionEnvelope,
    ) -> Result<(ContinuityNamespaceDescriptor, ContinuityPeerGrant), ContinuityDataspaceError> {
        let namespace = self
            .namespaces
            .get(&envelope.namespace_id)
            .cloned()
            .ok_or_else(|| ContinuityDataspaceError::UnknownNamespace(envelope.namespace_id.clone()))?;
        let key = (envelope.namespace_id.clone(), envelope.origin_node.clone(), envelope.owner_session.clone());
        let grant = self.grants.get(&key).cloned().ok_or_else(|| ContinuityDataspaceError::UnauthorizedNamespace {
            peer_node: envelope.origin_node.clone(),
            namespace_id: envelope.namespace_id.clone(),
            detail: "peer session holds no grant for namespace".to_string(),
        })?;
        Ok((namespace, grant))
    }

    fn prepare_query(
        &mut self,
        input: ContinuityQueryInput<'_>,
        is_lens: bool,
    ) -> Result<(crate::datum::RuntimeValue, crate::predicates::RuntimePattern), Box<ContinuityDenialReceipt>> {
        self.advance_tick(input.now_tick)
            .map_err(|err| Box::new(denial_from_err(input.namespace_id, input.peer_node, err)))?;
        let (namespace, grant) = self
            .lookup_query_scope(input, is_lens)
            .map_err(|err| Box::new(denial_from_err(input.namespace_id, input.peer_node, err)))?;
        validate_query_pattern(&namespace, &grant, input.pattern_bytes)
            .map_err(|err| Box::new(denial_from_err(input.namespace_id, input.peer_node, err)))
    }

    fn lookup_query_scope(
        &self,
        input: ContinuityQueryInput<'_>,
        is_lens: bool,
    ) -> Result<(ContinuityNamespaceDescriptor, ContinuityPeerGrant), ContinuityDataspaceError> {
        let namespace = self
            .namespaces
            .get(input.namespace_id)
            .cloned()
            .ok_or_else(|| ContinuityDataspaceError::UnknownNamespace(input.namespace_id.to_string()))?;
        let key = (input.namespace_id.to_string(), input.peer_node.to_string(), input.owner_session.to_string());
        let grant = self.grants.get(&key).cloned().ok_or_else(|| ContinuityDataspaceError::UnauthorizedNamespace {
            peer_node: input.peer_node.to_string(),
            namespace_id: input.namespace_id.to_string(),
            detail: "session holds no grant for namespace".to_string(),
        })?;
        let has_perm = if is_lens {
            grant.can_query_lens
        } else {
            grant.can_observe
        };
        if !has_perm || grant.expires_tick <= input.now_tick {
            return Err(ContinuityDataspaceError::UnauthorizedNamespace {
                peer_node: input.peer_node.to_string(),
                namespace_id: input.namespace_id.to_string(),
                detail: "grant expired or lacks observe/lens permission".to_string(),
            });
        }
        Ok((namespace, grant))
    }

    fn record_active_session_fence(&mut self, key: SessionKey, envelope: &ContinuityAssertionEnvelope) {
        let prior = self.session_fences.get(&key).copied().unwrap_or_default();
        self.session_fences.insert(key, ContinuitySessionFence {
            active_generation: prior.active_generation.max(envelope.service_generation),
            fenced_through_generation: prior.fenced_through_generation,
            active_lease_epoch: prior.active_lease_epoch.max(envelope.lease_epoch),
            fenced_through_lease_epoch: prior.fenced_through_lease_epoch,
        });
    }

    fn check_assertion_fences(
        &self,
        namespace: &ContinuityNamespaceDescriptor,
        grant: &ContinuityPeerGrant,
        envelope: &ContinuityAssertionEnvelope,
        now_tick: u64,
    ) -> Result<(), ContinuityDataspaceError> {
        if !grant.can_assert || grant.expires_tick <= now_tick || grant.capability_id != envelope.capability_id {
            return Err(ContinuityDataspaceError::UnauthorizedNamespace {
                peer_node: envelope.origin_node.clone(),
                namespace_id: envelope.namespace_id.clone(),
                detail: "grant expired, read-only, or capability_id mismatch".to_string(),
            });
        }
        if self.revoked_capabilities.contains(&envelope.capability_id) {
            return Err(ContinuityDataspaceError::CapabilityRevoked {
                capability_id: envelope.capability_id.clone(),
            });
        }
        if envelope.lease_expires_tick <= now_tick {
            return Err(ContinuityDataspaceError::LeaseExpired {
                now_tick,
                lease_expires_tick: envelope.lease_expires_tick,
            });
        }
        let ttl = envelope.lease_expires_tick.saturating_sub(now_tick);
        if ttl > namespace.max_lease_ttl_ticks {
            return Err(ContinuityDataspaceError::InvalidLeaseTtl {
                ttl_ticks: ttl,
                max_ticks: namespace.max_lease_ttl_ticks,
            });
        }
        if envelope.service_generation < namespace.active_generation {
            return Err(ContinuityDataspaceError::StaleGeneration {
                min_generation: namespace.active_generation,
                presented_generation: envelope.service_generation,
            });
        }
        let key = (envelope.namespace_id.clone(), envelope.origin_node.clone(), envelope.owner_session.clone());
        if let Some(fence) = self.session_fences.get(&key) {
            if fence.is_generation_stale(envelope.service_generation) {
                return Err(ContinuityDataspaceError::StaleGeneration {
                    min_generation: fence.min_generation(),
                    presented_generation: envelope.service_generation,
                });
            }
            if fence.is_lease_epoch_stale(envelope.lease_epoch) {
                return Err(ContinuityDataspaceError::StaleLeaseEpoch {
                    min_epoch: fence.min_lease_epoch(),
                    presented_epoch: envelope.lease_epoch,
                });
            }
        }
        Ok(())
    }
}

fn validate_query_pattern(
    namespace: &ContinuityNamespaceDescriptor,
    grant: &ContinuityPeerGrant,
    pattern_bytes: &[u8],
) -> Result<(crate::datum::RuntimeValue, crate::predicates::RuntimePattern), ContinuityDataspaceError> {
    let packed =
        molten_preserves_core::reader::decode_canonical(pattern_bytes, &namespace.shape_bounds.decode_limits())
            .map_err(|err| ContinuityDataspaceError::NonCanonicalOrOversizedPayload {
                detail: format!("{err}"),
            })?;
    let pattern_val = crate::datum::RuntimeValue::new(packed);
    const MAX_PATTERN_BYTES_U64: u64 = {
        const { assert!(usize::BITS <= u64::BITS) };
        MAX_INTEREST_PATTERN_BYTES as u64
    };
    let parsed = validate_interest_pattern(&pattern_val, MAX_PATTERN_BYTES_U64).map_err(|err| {
        ContinuityDataspaceError::NonCanonicalOrOversizedPayload {
            detail: format!("{err}"),
        }
    })?;
    let pattern_label = match &parsed {
        crate::predicates::RuntimePattern::Record { label, .. } => Some(label.as_str()),
        crate::predicates::RuntimePattern::Exact(value) => value_record_label(value),
        crate::predicates::RuntimePattern::Wildcard { .. } => None,
    };
    let allowed_kind = pattern_label.and_then(ContinuityAssertionKind::from_record_label);
    if !allowed_kind.is_some_and(|kind| {
        namespace.allowed_record_kinds.contains(&kind) && grant.allowed_record_kinds.contains(&kind)
    }) {
        return Err(ContinuityDataspaceError::UndeclaredRecordKind {
            label: pattern_label.unwrap_or("<wildcard>").to_string(),
        });
    }
    Ok((pattern_val, parsed))
}

pub(super) fn namespace_facet_id(namespace_id: &str, owner_session: &str) -> String {
    format!("{namespace_id}::{owner_session}")
}

pub(super) fn split_namespace_facet_id(facet_id: &str) -> Option<(&str, &str)> {
    facet_id.split_once("::")
}

pub(super) fn filter_namespace_notifications(
    namespace_id: &str,
    notifications: Vec<FederatedNotification>,
) -> Vec<FederatedNotification> {
    let prefix = format!("{namespace_id}::");
    notifications
        .into_iter()
        .filter(|note| match note {
            FederatedNotification::Asserted {
                observer_facet,
                origin_facet,
                ..
            }
            | FederatedNotification::Retracted {
                observer_facet,
                origin_facet,
                ..
            } => observer_facet.starts_with(&prefix) && origin_facet.starts_with(&prefix),
            FederatedNotification::Revoked { .. } => true,
        })
        .collect()
}

pub(super) fn denial_from_err(
    namespace_id: &str,
    origin_node: &str,
    err: ContinuityDataspaceError,
) -> ContinuityDenialReceipt {
    let reason = err.reason_code();
    let detail = format!("{err:?}");
    build_denial_receipt(namespace_id, origin_node, reason, detail)
}

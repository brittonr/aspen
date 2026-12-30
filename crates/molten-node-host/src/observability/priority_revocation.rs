//! Priority revocation lane on `molten/observe/1` with `<100 ms` enforcement telemetry,
//! immediate `ObserveGrantFence` invalidation, bounded denylist tracking, and direct
//! `molten-dataspace-core::continuity::ContinuityDataspaceReplica` convergent retraction.
//!
//! Priority revocations bypass normal telemetry watcher queues so slow observability subscribers
//! can never delay mid-stream capability revocation or post-revocation reconnect refusal.
// r[impl molten.authority.midstream_observe_revocation]
// r[impl molten.authority.ephemeral_hardware_attested_leases]

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use molten_dataspace_core::continuity::ContinuityAuthorityLossInput;
use molten_dataspace_core::continuity::ContinuityDataspaceError;
use molten_dataspace_core::continuity::ContinuityDataspaceReplica;
use molten_dataspace_core::continuity::ContinuityRetractionOutcome;

use super::ObserveGrantFence;

/// Required scope for publishing or subscribing to the priority revocation lane on
/// `molten/observe/1`.
pub const SCOPE_PRIORITY_REVOCATION: &str = "observe:priority-revocation";
/// Hard fleet-wide mid-stream revocation enforcement SLO ceiling in milliseconds (`<100 ms`).
pub const PRIORITY_REVOCATION_SLO_MS: u64 = 100;
/// Bounded maximum number of revoked capabilities tracked per host lane before pruning expired
/// entries fail-closed.
pub const MAX_TRACKED_REVOKED_CAPABILITIES: usize = 4_096;

/// Canonical priority revocation directive delivered over the `molten/observe/1` priority lane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriorityRevocationDirective {
    pub revocation_id: String,
    pub capability_id: String,
    pub namespace_id: String,
    pub origin_node: String,
    pub owner_session: String,
    pub target_endpoint_id: String,
    pub revocation_epoch: u64,
    pub revoked_by_node: String,
    pub reason: String,
    pub issued_at_tick: u64,
    pub original_lease_expires_at_tick: u64,
    pub authority_signature_ref: String,
}

/// Typed fail-closed errors returned by [`ObservePriorityRevocationLane`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PriorityRevocationLaneError {
    EmptyField(&'static str),
    InvalidAuthoritySignatureRef,
    InvalidRevocationEpoch,
    InvalidLeaseExpiryHorizon,
    RevocationDenylistCapacityExhausted,
    CapabilityRevoked {
        capability_id: String,
        revocation_id: String,
        original_lease_expires_at_tick: u64,
    },
    SloExceeded {
        observed_ms: u64,
        limit_ms: u64,
    },
    DataspaceRetractionDenied(ContinuityDataspaceError),
}

impl core::fmt::Display for PriorityRevocationLaneError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::EmptyField(field) => write!(f, "priority revocation directive field `{field}` must not be empty"),
            Self::InvalidAuthoritySignatureRef => {
                f.write_str("priority revocation directive requires a canonical blake3 authority signature ref")
            }
            Self::InvalidRevocationEpoch => f.write_str("priority revocation epoch must be positive"),
            Self::InvalidLeaseExpiryHorizon => f.write_str("original lease expiry tick must be >= issued_at_tick"),
            Self::RevocationDenylistCapacityExhausted => {
                f.write_str("priority revocation denylist capacity exhausted (fail-closed)")
            }
            Self::CapabilityRevoked {
                capability_id,
                revocation_id,
                original_lease_expires_at_tick,
            } => write!(
                f,
                "capability `{capability_id}` revoked by `{revocation_id}` before original expiry tick {original_lease_expires_at_tick}"
            ),
            Self::SloExceeded { observed_ms, limit_ms } => {
                write!(f, "priority revocation propagation {observed_ms}ms exceeded <={limit_ms}ms SLO")
            }
            Self::DataspaceRetractionDenied(err) => {
                write!(f, "continuity dataspace retraction denied: {err:?}")
            }
        }
    }
}

impl core::error::Error for PriorityRevocationLaneError {}

/// Recorded entry in the bounded revoked-capability denylist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevokedCapabilityRecord {
    pub revocation_id: String,
    pub capability_id: String,
    pub revocation_epoch: u64,
    pub revoked_at_tick: u64,
    pub original_lease_expires_at_tick: u64,
}

/// Host-side priority revocation enforcement summary returned after fencing the grant fence and
/// retracting bound Continuity dataspace assertions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostRevocationEnforcementOutcome {
    pub revocation_id: String,
    pub capability_id: String,
    pub new_observe_generation: u64,
    pub dataspace_retraction: Option<ContinuityRetractionOutcome>,
    pub observed_propagation_ms: u64,
    pub within_slo: bool,
}

/// Priority revocation lane attached to a node's [`ObserveGrantFence`].
///
/// Preempts normal telemetry traffic: applying a revocation atomically revokes the capability in
/// [`ObserveGrantFence`], records it in the bounded denylist, and retracts bound Continuity
/// dataspace assertions in [`ContinuityDataspaceReplica`] without waiting for lease expiry.
// r[impl molten.authority.midstream_observe_revocation]
// r[impl molten.authority.ephemeral_hardware_attested_leases]
#[derive(Debug, Clone)]
pub struct ObservePriorityRevocationLane {
    fence: ObserveGrantFence,
    revoked_capabilities: BTreeMap<String, RevokedCapabilityRecord>,
    revoked_endpoints: BTreeSet<String>,
}

impl ObservePriorityRevocationLane {
    #[must_use]
    pub fn new(fence: ObserveGrantFence) -> Self {
        Self {
            fence,
            revoked_capabilities: BTreeMap::new(),
            revoked_endpoints: BTreeSet::new(),
        }
    }

    #[must_use]
    pub const fn fence(&self) -> &ObserveGrantFence {
        &self.fence
    }

    #[must_use]
    pub fn is_capability_revoked(&self, capability_id: &str) -> bool {
        self.revoked_capabilities.contains_key(capability_id) || self.fence.is_grant_revoked(capability_id)
    }

    #[must_use]
    pub fn is_endpoint_revoked(&self, endpoint_id: &str) -> bool {
        self.revoked_endpoints.contains(endpoint_id)
    }

    /// Reject reconnect or re-use of a revoked capability fail-closed even when `now_tick` is
    /// strictly before the capability's original lease expiry tick.
    ///
    /// # Errors
    /// Returns [`PriorityRevocationLaneError::CapabilityRevoked`] if `capability_id` has been
    /// revoked.
    // r[impl molten.authority.midstream_observe_revocation]
    pub fn check_capability_not_revoked(&self, capability_id: &str) -> Result<(), PriorityRevocationLaneError> {
        if let Some(record) = self.revoked_capabilities.get(capability_id) {
            return Err(PriorityRevocationLaneError::CapabilityRevoked {
                capability_id: record.capability_id.clone(),
                revocation_id: record.revocation_id.clone(),
                original_lease_expires_at_tick: record.original_lease_expires_at_tick,
            });
        }
        if self.fence.is_grant_revoked(capability_id) {
            return Err(PriorityRevocationLaneError::CapabilityRevoked {
                capability_id: capability_id.to_owned(),
                revocation_id: String::from("fence-revoked"),
                original_lease_expires_at_tick: 0,
            });
        }
        Ok(())
    }
}

/// Host enforcement context passed to [`ObservePriorityRevocationLane::apply_revocation`].
pub struct HostEnforcementInput<'a> {
    pub authenticated_sender: &'a str,
    pub replica: Option<&'a mut ContinuityDataspaceReplica>,
    pub now_tick: u64,
    pub observed_propagation_ms: u64,
    pub should_enforce_slo: bool,
}

impl ObservePriorityRevocationLane {
    /// Validate `directive`, record the capability and endpoint in the bounded host denylist,
    /// bump [`ObserveGrantFence`], and optionally retract bound Continuity dataspace assertions in
    /// `input.replica`.
    ///
    /// # Errors
    /// Returns [`PriorityRevocationLaneError`] fail-closed if the directive is malformed, exceeds
    /// denylist capacity, violates the `<100 ms` SLO when `input.should_enforce_slo` is set, or
    /// fails authenticated dataspace retraction.
    // r[impl molten.authority.midstream_observe_revocation]
    // r[impl molten.authority.ephemeral_hardware_attested_leases]
    pub fn apply_revocation(
        &mut self,
        directive: &PriorityRevocationDirective,
        input: HostEnforcementInput<'_>,
    ) -> Result<HostRevocationEnforcementOutcome, PriorityRevocationLaneError> {
        let HostEnforcementInput {
            authenticated_sender,
            replica,
            now_tick,
            observed_propagation_ms,
            should_enforce_slo,
        } = input;
        validate_directive(directive)?;
        self.prepare_denylist_slot(&directive.capability_id, now_tick)?;

        let dataspace_retraction = match replica {
            Some(rep) => {
                let input = ContinuityAuthorityLossInput {
                    namespace_id: directive.namespace_id.clone(),
                    origin_node: directive.origin_node.clone(),
                    owner_session: directive.owner_session.clone(),
                    capability_id: directive.capability_id.clone(),
                    revocation_epoch: directive.revocation_epoch,
                    revoked_by_node: directive.revoked_by_node.clone(),
                    reason: directive.reason.clone(),
                };
                let outcome = rep
                    .retract_authority_loss(authenticated_sender, &input, now_tick)
                    .map_err(PriorityRevocationLaneError::DataspaceRetractionDenied)?;
                Some(outcome)
            }
            None => None,
        };

        let new_observe_generation = self.fence.revoke_grant(directive.capability_id.clone());
        self.revoked_capabilities.insert(directive.capability_id.clone(), RevokedCapabilityRecord {
            revocation_id: directive.revocation_id.clone(),
            capability_id: directive.capability_id.clone(),
            revocation_epoch: directive.revocation_epoch,
            revoked_at_tick: now_tick,
            original_lease_expires_at_tick: directive.original_lease_expires_at_tick,
        });
        if !directive.target_endpoint_id.is_empty() {
            self.revoked_endpoints.insert(directive.target_endpoint_id.clone());
        }

        let is_within_slo = observed_propagation_ms < PRIORITY_REVOCATION_SLO_MS;
        if should_enforce_slo && !is_within_slo {
            return Err(PriorityRevocationLaneError::SloExceeded {
                observed_ms: observed_propagation_ms,
                limit_ms: PRIORITY_REVOCATION_SLO_MS,
            });
        }

        Ok(HostRevocationEnforcementOutcome {
            revocation_id: directive.revocation_id.clone(),
            capability_id: directive.capability_id.clone(),
            new_observe_generation,
            dataspace_retraction,
            observed_propagation_ms,
            within_slo: is_within_slo,
        })
    }

    fn prepare_denylist_slot(&mut self, capability_id: &str, now_tick: u64) -> Result<(), PriorityRevocationLaneError> {
        if self.revoked_capabilities.contains_key(capability_id)
            || self.revoked_capabilities.len() < MAX_TRACKED_REVOKED_CAPABILITIES
        {
            return Ok(());
        }
        // Evict only entries whose original lease expiry has already elapsed before failing closed.
        self.revoked_capabilities.retain(|_, rec| rec.original_lease_expires_at_tick > now_tick);
        if self.revoked_capabilities.len() >= MAX_TRACKED_REVOKED_CAPABILITIES {
            return Err(PriorityRevocationLaneError::RevocationDenylistCapacityExhausted);
        }
        Ok(())
    }
}

fn validate_directive(directive: &PriorityRevocationDirective) -> Result<(), PriorityRevocationLaneError> {
    if directive.revocation_id.trim().is_empty() {
        return Err(PriorityRevocationLaneError::EmptyField("revocation_id"));
    }
    if directive.capability_id.trim().is_empty() {
        return Err(PriorityRevocationLaneError::EmptyField("capability_id"));
    }
    if directive.namespace_id.trim().is_empty() {
        return Err(PriorityRevocationLaneError::EmptyField("namespace_id"));
    }
    if directive.origin_node.trim().is_empty() {
        return Err(PriorityRevocationLaneError::EmptyField("origin_node"));
    }
    if directive.owner_session.trim().is_empty() {
        return Err(PriorityRevocationLaneError::EmptyField("owner_session"));
    }
    if directive.revoked_by_node.trim().is_empty() {
        return Err(PriorityRevocationLaneError::EmptyField("revoked_by_node"));
    }
    if directive.reason.trim().is_empty() {
        return Err(PriorityRevocationLaneError::EmptyField("reason"));
    }
    if directive.revocation_epoch == 0 {
        return Err(PriorityRevocationLaneError::InvalidRevocationEpoch);
    }
    if directive.original_lease_expires_at_tick < directive.issued_at_tick {
        return Err(PriorityRevocationLaneError::InvalidLeaseExpiryHorizon);
    }
    if !molten_core::protocol_oracle::is_content_ref(&directive.authority_signature_ref) {
        return Err(PriorityRevocationLaneError::InvalidAuthoritySignatureRef);
    }
    Ok(())
}

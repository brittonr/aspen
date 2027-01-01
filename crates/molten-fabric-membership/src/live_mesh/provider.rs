//! Live [`MeshMembershipProvider`] strictly separating advisory authenticated peer probes from
//! Raft-committed authoritative membership and placement epochs.
// r[impl molten.fabric_membership.live_liveness_and_epoch_placement]

use crate::MembershipPlacementProvider;

/// Maximum number of members tracked in a live [`MeshMembershipProvider`] epoch.
pub const MAX_LIVE_MESH_MEMBERS: usize = 4_096;

/// Live membership provider backed by Raft-committed authoritative epochs and fed by strictly
/// advisory authenticated peer liveness probes.
///
/// Never relies on manual `replace_snapshot` calls, never admits unauthenticated or revoked
/// probes, and never promotes uncommitted advisory observations into membership or placement
/// authority.
// r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
#[derive(Debug, Clone)]
pub struct MeshMembershipProvider {
    pub(super) source_profile: crate::MembershipSourceProfile,
    pub(super) required_compatibility_ref: String,
    pub(super) auth_registry: super::keyring::PeerProbeAuthRegistry,
    pub(super) liveness: super::types::LivenessWindowConfig,
    pub(super) authoritative_epoch: super::types::AuthoritativeMembershipEpoch,
    pub(super) advisory_observations: std::collections::BTreeMap<String, super::types::AdvisoryProbeObservation>,
    pub(super) last_heartbeat_ticks: std::collections::BTreeMap<String, u64>,
    pub(super) rejected_probe_count: u64,
}

impl MeshMembershipProvider {
    /// Construct a live [`MeshMembershipProvider`] from an initial Raft-committed
    /// [`AuthoritativeMembershipEpoch`].
    pub fn new(
        source_profile: crate::MembershipSourceProfile,
        required_compatibility_ref: String,
        auth_registry: super::keyring::PeerProbeAuthRegistry,
        liveness: super::types::LivenessWindowConfig,
        initial_epoch: super::types::AuthoritativeMembershipEpoch,
    ) -> Result<Self, super::types::LiveMeshError> {
        if source_profile.provider_kind != crate::MembershipProviderKind::ConsistencyBacked {
            return Err(super::types::LiveMeshError::InvalidLivenessConfig {
                reason: "MeshMembershipProvider requires MembershipProviderKind::ConsistencyBacked".to_owned(),
            });
        }
        if liveness.suspect_after_ticks == 0
            || liveness.unavailable_after_ticks <= liveness.suspect_after_ticks
            || liveness.observation_ttl_ticks == 0
        {
            return Err(super::types::LiveMeshError::InvalidLivenessConfig {
                reason: "require 0 < suspect_after_ticks < unavailable_after_ticks and positive observation_ttl_ticks"
                    .to_owned(),
            });
        }
        super::quorum::validate_commit_proof(
            &initial_epoch.commit_proof,
            initial_epoch.membership_epoch,
            initial_epoch.placement_epoch,
        )?;
        if initial_epoch.view.members.len() > MAX_LIVE_MESH_MEMBERS {
            return Err(super::types::LiveMeshError::InvalidLivenessConfig {
                reason: format!("initial membership view exceeds maximum live mesh capacity ({MAX_LIVE_MESH_MEMBERS})"),
            });
        }
        let mut last_heartbeat_ticks = std::collections::BTreeMap::new();
        for member in &initial_epoch.view.members {
            if last_heartbeat_ticks.len() >= MAX_LIVE_MESH_MEMBERS {
                return Err(super::types::LiveMeshError::InvalidLivenessConfig {
                    reason: format!(
                        "heartbeat tracking table exceeds maximum live mesh capacity ({MAX_LIVE_MESH_MEMBERS})"
                    ),
                });
            }
            last_heartbeat_ticks.insert(member.node_id.clone(), initial_epoch.observed_now_ticks);
        }
        Ok(Self {
            source_profile,
            required_compatibility_ref,
            auth_registry,
            liveness,
            authoritative_epoch: initial_epoch,
            advisory_observations: std::collections::BTreeMap::new(),
            last_heartbeat_ticks,
            rejected_probe_count: 0,
        })
    }

    #[must_use]
    pub const fn authoritative_epoch(&self) -> &super::types::AuthoritativeMembershipEpoch {
        &self.authoritative_epoch
    }

    #[must_use]
    pub const fn advisory_observations(
        &self,
    ) -> &std::collections::BTreeMap<String, super::types::AdvisoryProbeObservation> {
        &self.advisory_observations
    }

    #[must_use]
    pub const fn rejected_probe_count(&self) -> u64 {
        self.rejected_probe_count
    }

    pub fn auth_registry_mut(&mut self) -> &mut super::keyring::PeerProbeAuthRegistry {
        &mut self.auth_registry
    }

    /// Ingest an authenticated peer probe as a strictly non-authoritative
    /// [`AdvisoryProbeObservation`].
    ///
    /// Unauthenticated, forged, out-of-scope, or revoked probes are rejected fail-closed without
    /// altering authoritative epochs or advisory state.
    // r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
    pub fn ingest_probe(
        &mut self,
        probe: &super::types::SignedPeerProbe,
        now_ticks: u64,
    ) -> Result<
        (super::types::AdvisoryProbeObservation, Option<super::types::EpochTransitionProposal>),
        super::types::LiveMeshError,
    > {
        let event_ref = match super::keyring::verify_peer_probe(&self.auth_registry, probe) {
            Ok(event_ref) => event_ref,
            Err(err) => {
                self.rejected_probe_count = self.rejected_probe_count.saturating_add(1);
                return Err(err);
            }
        };
        let (subject, class, proposal) = match &probe.kind {
            super::types::PeerProbeKind::Heartbeat => {
                self.last_heartbeat_ticks.insert(probe.sender_node_id.clone(), now_ticks);
                (probe.sender_node_id.clone(), crate::FailureObservationClass::Reachable, None)
            }
            super::types::PeerProbeKind::SuspectPeer { target_node_id } => {
                (target_node_id.clone(), crate::FailureObservationClass::Suspected, None)
            }
            super::types::PeerProbeKind::JoinIntent { descriptor } => {
                let prop = self.build_proposal(now_ticks, super::types::EpochTransitionKind::AdmitJoin {
                    descriptor: descriptor.clone(),
                    eligibility_ref: event_ref.clone(),
                })?;
                (descriptor.node_id.clone(), crate::FailureObservationClass::Reachable, Some(prop))
            }
            super::types::PeerProbeKind::DrainIntent => {
                let prop = self.build_proposal(now_ticks, super::types::EpochTransitionKind::MarkDraining {
                    subject_node_id: probe.sender_node_id.clone(),
                    supporting_event_refs: vec![event_ref.clone()],
                })?;
                (probe.sender_node_id.clone(), crate::FailureObservationClass::Suspected, Some(prop))
            }
        };
        let observation = super::types::AdvisoryProbeObservation {
            subject_node_id: subject.clone(),
            reporter_node_id: probe.sender_node_id.clone(),
            class,
            observed_at_ticks: now_ticks,
            valid_until_ticks: now_ticks.saturating_add(self.liveness.observation_ttl_ticks),
            supporting_event_refs: vec![event_ref],
            authority_claim: super::types::AdvisoryAuthorityClaim::NonAuthoritativeAdvisoryOnly,
            committed_in_raft: false,
        };
        self.advisory_observations.insert(subject, observation.clone());
        Ok((observation, proposal))
    }

    /// Evaluate bounded suspicion and unavailability windows at `now_ticks`.
    ///
    /// Updates strictly advisory observations and emits deterministic [`EpochTransitionProposal`]s
    /// for Raft commit whenever a member exceeds `unavailable_after_ticks`. Never mutates
    /// [`Self::authoritative_epoch`].
    // r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
    pub fn evaluate_liveness_tick(
        &mut self,
        now_ticks: u64,
    ) -> Result<Vec<super::types::EpochTransitionProposal>, super::types::LiveMeshError> {
        let member_count = self.authoritative_epoch.view.members.len();
        if member_count > MAX_LIVE_MESH_MEMBERS {
            return Err(super::types::LiveMeshError::InvalidLivenessConfig {
                reason: format!(
                    "authoritative membership view exceeds maximum live mesh capacity ({MAX_LIVE_MESH_MEMBERS})"
                ),
            });
        }
        let mut proposals = Vec::with_capacity(member_count);
        let detector_reporter = "local-liveness-detector".to_owned();
        let member_ids: Vec<String> = self.authoritative_epoch.view.members.iter().map(|m| m.node_id.clone()).collect();
        for node_id in member_ids {
            let last_seen = self.last_heartbeat_ticks.get(&node_id).copied().unwrap_or(0);
            let silence = now_ticks.saturating_sub(last_seen);
            if silence < self.liveness.suspect_after_ticks {
                continue;
            }
            let event_ref = canonical_tick_event_ref(&node_id, now_ticks, silence)?;
            let class = if silence >= self.liveness.unavailable_after_ticks {
                crate::FailureObservationClass::Unavailable
            } else {
                crate::FailureObservationClass::Suspected
            };
            let obs = super::types::AdvisoryProbeObservation {
                subject_node_id: node_id.clone(),
                reporter_node_id: detector_reporter.clone(),
                class,
                observed_at_ticks: now_ticks,
                valid_until_ticks: now_ticks.saturating_add(self.liveness.observation_ttl_ticks),
                supporting_event_refs: vec![event_ref.clone()],
                authority_claim: super::types::AdvisoryAuthorityClaim::NonAuthoritativeAdvisoryOnly,
                committed_in_raft: false,
            };
            self.advisory_observations.insert(node_id.clone(), obs);
            if class == crate::FailureObservationClass::Unavailable && !self.is_already_committed_unavailable(&node_id)
            {
                if proposals.len() >= MAX_LIVE_MESH_MEMBERS {
                    return Err(super::types::LiveMeshError::InvalidLivenessConfig {
                        reason: format!(
                            "liveness proposals exceeded maximum live mesh capacity ({MAX_LIVE_MESH_MEMBERS})"
                        ),
                    });
                }
                let proposal = self.build_proposal(now_ticks, super::types::EpochTransitionKind::MarkUnavailable {
                    subject_node_id: node_id,
                    supporting_event_refs: vec![event_ref],
                })?;
                proposals.push(proposal);
            }
        }
        Ok(proposals)
    }

    fn build_proposal(
        &self,
        observed_at_ticks: u64,
        kind: super::types::EpochTransitionKind,
    ) -> Result<super::types::EpochTransitionProposal, super::types::LiveMeshError> {
        let base_membership_epoch = self.authoritative_epoch.membership_epoch;
        let target_membership_epoch = base_membership_epoch.saturating_add(1);
        let target_placement_epoch = self.authoritative_epoch.placement_epoch.saturating_add(1);
        let proposal_digest_ref = super::keyring::canonical_proposal_digest(
            base_membership_epoch,
            target_membership_epoch,
            target_placement_epoch,
            observed_at_ticks,
            &kind,
        )?;
        Ok(super::types::EpochTransitionProposal {
            proposal_digest_ref,
            base_membership_epoch,
            target_membership_epoch,
            target_placement_epoch,
            observed_at_ticks,
            kind,
        })
    }

    fn is_already_committed_unavailable(&self, node_id: &str) -> bool {
        self.authoritative_epoch
            .committed_failure_observations
            .iter()
            .any(|obs| obs.subject_node_id == node_id && obs.class == crate::FailureObservationClass::Unavailable)
    }
}

impl MembershipPlacementProvider for MeshMembershipProvider {
    fn provider_kind(&self) -> crate::MembershipProviderKind {
        crate::MembershipProviderKind::ConsistencyBacked
    }

    /// Emit ONLY the Raft-committed [`AuthoritativeMembershipEpoch`] snapshot — never leaking
    /// uncommitted advisory peer probes.
    fn snapshot(&mut self) -> molten_transport_fabric::fabric::FabricPortResult<crate::MembershipProviderSnapshot> {
        if self.source_profile.provider_kind != crate::MembershipProviderKind::ConsistencyBacked {
            return Err(molten_transport_fabric::fabric::FabricPortError::malformed(
                "MeshMembershipProvider must remain ConsistencyBacked",
            ));
        }
        Ok(crate::MembershipProviderSnapshot {
            profile: self.source_profile.clone(),
            view: self.authoritative_epoch.view.clone(),
            descriptors: self.authoritative_epoch.descriptors.clone(),
            detector_profiles: vec![self.liveness.detector_profile.clone()],
            failure_observations: self.authoritative_epoch.committed_failure_observations.clone(),
            reservations: self.authoritative_epoch.reservations.clone(),
            observed_now_ticks: self.authoritative_epoch.observed_now_ticks,
            required_compatibility_ref: self.required_compatibility_ref.clone(),
        })
    }
}

fn canonical_tick_event_ref(
    node_id: &str,
    now_ticks: u64,
    silence: u64,
) -> Result<String, super::types::LiveMeshError> {
    let val = molten_preserves_shell::record("live-mesh-liveness-tick-v1", vec![
        molten_preserves_shell::string(node_id),
        molten_preserves_shell::u64_value(now_ticks),
        molten_preserves_shell::u64_value(silence),
    ]);
    molten_preserves_shell::canonical_hash(&val).map_err(|err| super::types::LiveMeshError::InvalidLivenessConfig {
        reason: format!("hash liveness tick: {err}"),
    })
}

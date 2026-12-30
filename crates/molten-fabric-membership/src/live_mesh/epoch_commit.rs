//! Raft-committed authoritative epoch advancement and authoritative placement evaluation for
//! [`super::MeshMembershipProvider`].
// r[impl molten.fabric_membership.live_liveness_and_epoch_placement]

use super::auth::canonical_epoch_digest;
use super::auth::is_valid_blake3_ref;
use super::provider::MeshMembershipProvider;
use super::types::AdvisoryAuthorityClaim;
use super::types::AdvisoryProbeObservation;
use super::types::AuthoritativeMembershipEpoch;
use super::types::EpochTransitionKind;
use super::types::EpochTransitionProposal;
use super::types::LiveMeshError;
use super::types::LivenessWindowConfig;
use super::types::PlacementAuthorityDecision;
use super::types::RaftEpochCommitProof;
use crate::FAILURE_OBSERVATION_SCHEMA;
use crate::FailureObservation;
use crate::FailureObservationClass;
use crate::MAX_CONFIDENCE_BASIS_POINTS;
use crate::MembershipMember;
use crate::PlacementRequest;
use crate::plan_placement;
use crate::validate_membership_view;

impl MeshMembershipProvider {
    /// Advance the authoritative Raft-committed membership and placement epoch using a verified
    /// [`RaftEpochCommitProof`] for `proposal`.
    // r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
    pub fn commit_raft_epoch(
        &mut self,
        proposal: &EpochTransitionProposal,
        proof: RaftEpochCommitProof,
        observed_now_ticks: u64,
    ) -> Result<AuthoritativeMembershipEpoch, LiveMeshError> {
        if proposal.base_membership_epoch != self.authoritative_epoch.membership_epoch {
            return Err(LiveMeshError::NonMonotonicEpoch {
                current_membership_epoch: self.authoritative_epoch.membership_epoch,
                presented_membership_epoch: proposal.base_membership_epoch,
            });
        }
        if proof.proposal_digest_ref != proposal.proposal_digest_ref {
            return Err(LiveMeshError::InvalidCommitProof {
                reason: "commit proof proposal_digest_ref does not match proposal".to_owned(),
            });
        }
        if proof.membership_epoch <= self.authoritative_epoch.membership_epoch
            || proof.placement_epoch <= self.authoritative_epoch.placement_epoch
        {
            return Err(LiveMeshError::NonMonotonicEpoch {
                current_membership_epoch: self.authoritative_epoch.membership_epoch,
                presented_membership_epoch: proof.membership_epoch,
            });
        }
        validate_commit_proof(&proof, proposal.target_membership_epoch, proposal.target_placement_epoch)?;

        let mut next_view = self.authoritative_epoch.view.clone();
        next_view.epoch = proof.membership_epoch;
        next_view.source_evidence_ref = proof.raft_commit_receipt_ref.clone();
        next_view.observed_at_ticks = observed_now_ticks;
        next_view.valid_until_ticks = observed_now_ticks.saturating_add(self.source_profile.max_view_age_ticks);

        let mut next_descriptors = self.authoritative_epoch.descriptors.clone();
        let mut next_failures = self.authoritative_epoch.committed_failure_observations.clone();
        let mut next_drained = self.authoritative_epoch.drained_nodes.clone();

        let pending_failure = match &proposal.kind {
            EpochTransitionKind::MarkUnavailable {
                subject_node_id,
                supporting_event_refs,
            } => Some(build_committed_failure(
                &self.liveness,
                subject_node_id,
                FailureObservationClass::Unavailable,
                observed_now_ticks,
                supporting_event_refs,
            )),
            EpochTransitionKind::MarkRecovered {
                subject_node_id,
                supporting_event_refs,
            } => {
                next_drained.remove(subject_node_id);
                Some(build_committed_failure(
                    &self.liveness,
                    subject_node_id,
                    FailureObservationClass::Recovered,
                    observed_now_ticks,
                    supporting_event_refs,
                ))
            }
            EpochTransitionKind::AdmitJoin {
                descriptor,
                eligibility_ref,
            } => {
                if !next_view.members.iter().any(|m| m.node_id == descriptor.node_id) {
                    next_view.members.push(MembershipMember {
                        node_id: descriptor.node_id.clone(),
                        descriptor_ref: descriptor.descriptor_ref.clone(),
                        eligibility_ref: eligibility_ref.clone(),
                    });
                    next_view.members.sort_by(|a, b| a.node_id.cmp(&b.node_id));
                    next_descriptors.push(descriptor.clone());
                    next_descriptors.sort_by(|a, b| a.node_id.cmp(&b.node_id));
                }
                self.last_heartbeat_ticks.insert(descriptor.node_id.clone(), observed_now_ticks);
                None
            }
            EpochTransitionKind::MarkDraining {
                subject_node_id,
                supporting_event_refs,
            } => {
                next_drained.insert(subject_node_id.clone());
                Some(build_committed_failure(
                    &self.liveness,
                    subject_node_id,
                    FailureObservationClass::Unavailable,
                    observed_now_ticks,
                    supporting_event_refs,
                ))
            }
        };
        if let Some(observation) = pending_failure {
            next_failures.retain(|obs| obs.subject_node_id != observation.subject_node_id);
            next_failures.push(observation);
            next_failures.sort_by(|a, b| a.subject_node_id.cmp(&b.subject_node_id));
        }

        for obs in &mut next_failures {
            obs.observed_at_ticks = observed_now_ticks;
            obs.valid_until_ticks = observed_now_ticks.saturating_add(self.liveness.observation_ttl_ticks);
        }

        let member_ids: Vec<String> = next_view.members.iter().map(|m| m.node_id.clone()).collect();
        let epoch_digest_ref = canonical_epoch_digest(&super::auth::EpochDigestInput {
            membership_epoch: proof.membership_epoch,
            placement_epoch: proof.placement_epoch,
            raft_term: proof.raft_term,
            raft_log_index: proof.raft_log_index,
            raft_commit_receipt_ref: &proof.raft_commit_receipt_ref,
            member_ids: &member_ids,
        })?;
        let committed = AuthoritativeMembershipEpoch {
            membership_epoch: proof.membership_epoch,
            placement_epoch: proof.placement_epoch,
            commit_proof: proof,
            view: next_view,
            descriptors: next_descriptors,
            committed_failure_observations: next_failures,
            reservations: self.authoritative_epoch.reservations.clone(),
            drained_nodes: next_drained,
            observed_now_ticks,
            epoch_digest_ref,
        };
        self.authoritative_epoch = committed.clone();
        Ok(committed)
    }

    /// Evaluate deterministic placement strictly against the Raft-committed
    /// [`AuthoritativeMembershipEpoch`]. Uncommitted advisory observations confer zero authority.
    // r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
    pub fn authorize_placement(
        &self,
        request: &PlacementRequest,
        presented_membership_epoch: u64,
    ) -> Result<PlacementAuthorityDecision, LiveMeshError> {
        if presented_membership_epoch != self.authoritative_epoch.membership_epoch {
            return Err(LiveMeshError::NonMonotonicEpoch {
                current_membership_epoch: self.authoritative_epoch.membership_epoch,
                presented_membership_epoch,
            });
        }
        let admitted = validate_membership_view(
            &self.source_profile,
            &self.authoritative_epoch.view,
            &self.authoritative_epoch.descriptors,
            self.authoritative_epoch.observed_now_ticks,
            &self.required_compatibility_ref,
        )
        .map_err(|issues| LiveMeshError::InvalidPlacementInput {
            reason: format!("admit authoritative membership view failed: {issues:?}"),
        })?;
        let mut effective_request = request.clone();
        effective_request.now_ticks = self.authoritative_epoch.observed_now_ticks;
        effective_request.detector_profiles = vec![self.liveness.detector_profile.clone()];
        effective_request.failure_observations = self.authoritative_epoch.committed_failure_observations.clone();
        let outcome =
            plan_placement(&admitted, &effective_request).map_err(|issues| LiveMeshError::InvalidPlacementInput {
                reason: format!("plan authoritative placement failed: {issues:?}"),
            })?;
        Ok(PlacementAuthorityDecision {
            membership_epoch: self.authoritative_epoch.membership_epoch,
            placement_epoch: self.authoritative_epoch.placement_epoch,
            raft_term: self.authoritative_epoch.commit_proof.raft_term,
            raft_log_index: self.authoritative_epoch.commit_proof.raft_log_index,
            epoch_digest_ref: self.authoritative_epoch.epoch_digest_ref.clone(),
            outcome,
        })
    }

    /// Explicitly refuse to promote an uncommitted [`AdvisoryProbeObservation`] into placement
    /// authority.
    // r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
    pub fn authorize_placement_from_advisory(
        &self,
        observation: &AdvisoryProbeObservation,
    ) -> Result<PlacementAuthorityDecision, LiveMeshError> {
        if !observation.committed_in_raft
            || observation.authority_claim == AdvisoryAuthorityClaim::NonAuthoritativeAdvisoryOnly
        {
            return Err(LiveMeshError::UncommittedAdvisoryObservation {
                subject_node_id: observation.subject_node_id.clone(),
                reason: "advisory liveness observations require Raft commit before conferring placement authority"
                    .to_owned(),
            });
        }
        Err(LiveMeshError::UncommittedAdvisoryObservation {
            subject_node_id: observation.subject_node_id.clone(),
            reason: "use authorize_placement against a Raft-committed AuthoritativeMembershipEpoch".to_owned(),
        })
    }
}

pub(super) fn validate_commit_proof(
    proof: &RaftEpochCommitProof,
    expected_membership_epoch: u64,
    expected_placement_epoch: u64,
) -> Result<(), LiveMeshError> {
    if proof.raft_term == 0 || proof.raft_log_index == 0 || proof.fencing_token == 0 {
        return Err(LiveMeshError::InvalidCommitProof {
            reason: "raft_term, raft_log_index, and fencing_token must all be positive".to_owned(),
        });
    }
    if !is_valid_blake3_ref(&proof.raft_commit_receipt_ref) || !is_valid_blake3_ref(&proof.proposal_digest_ref) {
        return Err(LiveMeshError::InvalidCommitProof {
            reason: "raft_commit_receipt_ref and proposal_digest_ref must be valid blake3 digests".to_owned(),
        });
    }
    if proof.membership_epoch != expected_membership_epoch || proof.placement_epoch != expected_placement_epoch {
        return Err(LiveMeshError::InvalidCommitProof {
            reason: "commit proof epochs do not match target proposal epochs".to_owned(),
        });
    }
    Ok(())
}

fn build_committed_failure(
    liveness: &LivenessWindowConfig,
    subject_node_id: &str,
    class: FailureObservationClass,
    observed_at_ticks: u64,
    supporting_event_refs: &[String],
) -> FailureObservation {
    FailureObservation {
        schema: FAILURE_OBSERVATION_SCHEMA.to_owned(),
        subject_node_id: subject_node_id.to_owned(),
        detector_profile_ref: liveness.detector_profile.profile_ref.clone(),
        class,
        observed_at_ticks,
        valid_until_ticks: observed_at_ticks.saturating_add(liveness.observation_ttl_ticks),
        confidence_basis_points: MAX_CONFIDENCE_BASIS_POINTS,
        supporting_event_refs: supporting_event_refs.to_vec(),
    }
}

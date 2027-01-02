//! Raft-committed authoritative epoch advancement and authoritative placement evaluation for
//! [`super::LiveRosterSource`].
// r[impl molten.fabric_membership.live_liveness_and_epoch_placement]

struct NextEpochState {
    view: crate::MembershipView,
    descriptors: Vec<crate::NodeDescriptor>,
    failures: Vec<crate::FailureObservation>,
    drained: std::collections::BTreeSet<String>,
}

impl super::provider::LiveRosterSource {
    /// Advance the authoritative Raft-committed membership and placement epoch using a verified
    /// [`RaftEpochCommitProof`] for `proposal`.
    // r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
    pub fn commit_raft_epoch(
        &mut self,
        proposal: &super::types::EpochTransitionProposal,
        proof: super::types::RaftEpochCommitProof,
        observed_now_ticks: u64,
    ) -> Result<super::types::AuthoritativeRosterEpoch, super::types::LiveMeshError> {
        self.verify_epoch_proposal_and_proof(proposal, &proof)?;

        let mut next_view = self.authoritative_epoch.view.clone();
        next_view.epoch = proof.membership_epoch;
        next_view.source_evidence_ref = proof.raft_commit_receipt_ref.clone();
        next_view.observed_at_ticks = observed_now_ticks;
        next_view.valid_until_ticks = observed_now_ticks.saturating_add(self.source_profile.max_view_age_ticks);

        let mut next = NextEpochState {
            view: next_view,
            descriptors: self.authoritative_epoch.descriptors.clone(),
            failures: self.authoritative_epoch.committed_failure_observations.clone(),
            drained: self.authoritative_epoch.drained_nodes.clone(),
        };

        self.apply_epoch_transition_kind(&proposal.kind, observed_now_ticks, &mut next);

        let member_ids: Vec<String> = next.view.members.iter().map(|m| m.node_id.clone()).collect();
        let epoch_digest_ref = super::keyring::canonical_epoch_digest(&super::keyring::EpochDigestInput {
            membership_epoch: proof.membership_epoch,
            placement_epoch: proof.placement_epoch,
            raft_term: proof.raft_term,
            raft_log_index: proof.raft_log_index,
            raft_commit_receipt_ref: &proof.raft_commit_receipt_ref,
            member_ids: &member_ids,
        })?;
        let committed = super::types::AuthoritativeRosterEpoch {
            membership_epoch: proof.membership_epoch,
            placement_epoch: proof.placement_epoch,
            commit_proof: proof,
            view: next.view,
            descriptors: next.descriptors,
            committed_failure_observations: next.failures,
            reservations: self.authoritative_epoch.reservations.clone(),
            drained_nodes: next.drained,
            observed_now_ticks,
            epoch_digest_ref,
        };
        self.authoritative_epoch = committed.clone();
        debug_assert_eq!(self.authoritative_epoch.membership_epoch, committed.membership_epoch);
        debug_assert!(!committed.epoch_digest_ref.is_empty());
        Ok(committed)
    }

    fn verify_epoch_proposal_and_proof(
        &self,
        proposal: &super::types::EpochTransitionProposal,
        proof: &super::types::RaftEpochCommitProof,
    ) -> Result<(), super::types::LiveMeshError> {
        if proposal.base_membership_epoch != self.authoritative_epoch.membership_epoch {
            return Err(super::types::LiveMeshError::NonMonotonicEpoch {
                current_membership_epoch: self.authoritative_epoch.membership_epoch,
                presented_membership_epoch: proposal.base_membership_epoch,
            });
        }
        if proof.proposal_digest_ref != proposal.proposal_digest_ref {
            return Err(super::types::LiveMeshError::InvalidCommitProof {
                reason: "commit proof proposal_digest_ref does not match proposal".to_owned(),
            });
        }
        if proof.membership_epoch <= self.authoritative_epoch.membership_epoch
            || proof.placement_epoch <= self.authoritative_epoch.placement_epoch
        {
            return Err(super::types::LiveMeshError::NonMonotonicEpoch {
                current_membership_epoch: self.authoritative_epoch.membership_epoch,
                presented_membership_epoch: proof.membership_epoch,
            });
        }
        debug_assert_eq!(proof.proposal_digest_ref, proposal.proposal_digest_ref);
        debug_assert!(proof.membership_epoch > self.authoritative_epoch.membership_epoch);
        validate_commit_proof(proof, ExpectedEpochs {
            membership_epoch: proposal.target_membership_epoch,
            placement_epoch: proposal.target_placement_epoch,
        })
    }

    fn apply_epoch_transition_kind(
        &mut self,
        kind: &super::types::EpochTransitionKind,
        observed_now_ticks: u64,
        next: &mut NextEpochState,
    ) {
        let pending_failure = match kind {
            super::types::EpochTransitionKind::MarkUnavailable {
                subject_node_id,
                supporting_event_refs,
            } => Some(build_committed_failure(
                &self.liveness,
                subject_node_id,
                crate::FailureObservationClass::Unavailable,
                observed_now_ticks,
                supporting_event_refs,
            )),
            super::types::EpochTransitionKind::MarkRecovered {
                subject_node_id,
                supporting_event_refs,
            } => {
                next.drained.remove(subject_node_id);
                Some(build_committed_failure(
                    &self.liveness,
                    subject_node_id,
                    crate::FailureObservationClass::Recovered,
                    observed_now_ticks,
                    supporting_event_refs,
                ))
            }
            super::types::EpochTransitionKind::AdmitJoin {
                descriptor,
                eligibility_ref,
            } => {
                if !next.view.members.iter().any(|m| m.node_id == descriptor.node_id) {
                    next.view.members.push(crate::MembershipMember {
                        node_id: descriptor.node_id.clone(),
                        descriptor_ref: descriptor.descriptor_ref.clone(),
                        eligibility_ref: eligibility_ref.clone(),
                    });
                    next.view.members.sort_by(|a, b| a.node_id.cmp(&b.node_id));
                    next.descriptors.push(descriptor.clone());
                    next.descriptors.sort_by(|a, b| a.node_id.cmp(&b.node_id));
                }
                self.last_heartbeat_ticks.insert(descriptor.node_id.clone(), observed_now_ticks);
                None
            }
            super::types::EpochTransitionKind::MarkDraining {
                subject_node_id,
                supporting_event_refs,
            } => {
                next.drained.insert(subject_node_id.clone());
                Some(build_committed_failure(
                    &self.liveness,
                    subject_node_id,
                    crate::FailureObservationClass::Unavailable,
                    observed_now_ticks,
                    supporting_event_refs,
                ))
            }
        };
        if let Some(observation) = pending_failure {
            next.failures.retain(|obs| obs.subject_node_id != observation.subject_node_id);
            next.failures.push(observation);
            next.failures.sort_by(|a, b| a.subject_node_id.cmp(&b.subject_node_id));
        }
        for obs in &mut next.failures {
            obs.observed_at_ticks = observed_now_ticks;
            obs.valid_until_ticks = observed_now_ticks.saturating_add(self.liveness.observation_ttl_ticks);
        }
        debug_assert!(next.view.members.windows(2).all(|pair| pair[0].node_id <= pair[1].node_id));
        debug_assert!(next.failures.windows(2).all(|pair| pair[0].subject_node_id <= pair[1].subject_node_id));
    }

    /// Evaluate deterministic placement strictly against the Raft-committed
    /// [`AuthoritativeRosterEpoch`]. Uncommitted advisory observations confer zero authority.
    // r[impl molten.fabric_membership.live_liveness_and_epoch_placement]
    pub fn authorize_placement(
        &self,
        request: &crate::PlacementRequest,
        presented_membership_epoch: u64,
    ) -> Result<super::types::PlacementAuthorityDecision, super::types::LiveMeshError> {
        if presented_membership_epoch != self.authoritative_epoch.membership_epoch {
            return Err(super::types::LiveMeshError::NonMonotonicEpoch {
                current_membership_epoch: self.authoritative_epoch.membership_epoch,
                presented_membership_epoch,
            });
        }
        let admitted = crate::validate_membership_view(
            &self.source_profile,
            &self.authoritative_epoch.view,
            &self.authoritative_epoch.descriptors,
            self.authoritative_epoch.observed_now_ticks,
            &self.required_compatibility_ref,
        )
        .map_err(|issues| super::types::LiveMeshError::InvalidPlacementInput {
            reason: format!("admit authoritative membership view failed: {issues:?}"),
        })?;
        let mut effective_request = request.clone();
        effective_request.now_ticks = self.authoritative_epoch.observed_now_ticks;
        effective_request.detector_profiles = vec![self.liveness.detector_profile.clone()];
        effective_request.failure_observations = self.authoritative_epoch.committed_failure_observations.clone();
        let outcome = crate::plan_placement(&admitted, &effective_request).map_err(|issues| {
            super::types::LiveMeshError::InvalidPlacementInput {
                reason: format!("plan authoritative placement failed: {issues:?}"),
            }
        })?;
        debug_assert_eq!(presented_membership_epoch, self.authoritative_epoch.membership_epoch);
        debug_assert!(!self.authoritative_epoch.epoch_digest_ref.is_empty());
        Ok(super::types::PlacementAuthorityDecision {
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
        observation: &super::types::AdvisoryProbeObservation,
    ) -> Result<super::types::PlacementAuthorityDecision, super::types::LiveMeshError> {
        if !observation.committed_in_raft
            || observation.authority_claim == super::types::AdvisoryAuthorityClaim::NonAuthoritativeAdvisoryOnly
        {
            return Err(super::types::LiveMeshError::UncommittedAdvisoryObservation {
                subject_node_id: observation.subject_node_id.clone(),
                reason: "advisory liveness observations require Raft commit before conferring placement authority"
                    .to_owned(),
            });
        }
        Err(super::types::LiveMeshError::UncommittedAdvisoryObservation {
            subject_node_id: observation.subject_node_id.clone(),
            reason: "use authorize_placement against a Raft-committed AuthoritativeRosterEpoch".to_owned(),
        })
    }
}

pub(super) struct ExpectedEpochs {
    pub membership_epoch: u64,
    pub placement_epoch: u64,
}

pub(super) fn validate_commit_proof(
    proof: &super::types::RaftEpochCommitProof,
    expected: ExpectedEpochs,
) -> Result<(), super::types::LiveMeshError> {
    if proof.raft_term == 0 || proof.raft_log_index == 0 || proof.fencing_token == 0 {
        return Err(super::types::LiveMeshError::InvalidCommitProof {
            reason: "raft_term, raft_log_index, and fencing_token must all be positive".to_owned(),
        });
    }
    if !super::keyring::is_valid_blake3_ref(&proof.raft_commit_receipt_ref)
        || !super::keyring::is_valid_blake3_ref(&proof.proposal_digest_ref)
    {
        return Err(super::types::LiveMeshError::InvalidCommitProof {
            reason: "raft_commit_receipt_ref and proposal_digest_ref must be valid blake3 digests".to_owned(),
        });
    }
    if proof.membership_epoch != expected.membership_epoch || proof.placement_epoch != expected.placement_epoch {
        return Err(super::types::LiveMeshError::InvalidCommitProof {
            reason: "commit proof epochs do not match target proposal epochs".to_owned(),
        });
    }
    debug_assert!(proof.raft_term > 0 && proof.raft_log_index > 0);
    debug_assert_eq!(proof.membership_epoch, expected.membership_epoch);
    Ok(())
}

fn build_committed_failure(
    liveness: &super::types::LivenessWindowConfig,
    subject_node_id: &str,
    class: crate::FailureObservationClass,
    observed_at_ticks: u64,
    supporting_event_refs: &[String],
) -> crate::FailureObservation {
    crate::FailureObservation {
        schema: crate::FAILURE_OBSERVATION_SCHEMA.to_owned(),
        subject_node_id: subject_node_id.to_owned(),
        detector_profile_ref: liveness.detector_profile.profile_ref.clone(),
        class,
        observed_at_ticks,
        valid_until_ticks: observed_at_ticks.saturating_add(liveness.observation_ttl_ticks),
        confidence_basis_points: crate::MAX_CONFIDENCE_BASIS_POINTS,
        supporting_event_refs: supporting_event_refs.to_vec(),
    }
}

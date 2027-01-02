use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const OBSERVATION_TRANSITION_POSITION: u64 = 0;
const PLACEHOLDER_DIGEST: &str = "blake3:0000000000000000000000000000000000000000000000000000000000000000";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RolloutSightingCommitRequest {
    pub reservation: RolloutReleaseReservation,
    pub attempt: RolloutAttemptRecord,
    pub successor_commit: crate::world_commit::WorldCommitRef,
    pub logical_profile_ref: crate::world_commit::SnapshotProfileRef,
    pub observation_schema_ref: String,
    pub observation_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RolloutSightingCommitPlan {
    pub parent_commit: crate::world_commit::WorldCommitRef,
    pub successor_commit: crate::world_commit::WorldCommitRef,
    pub observation_ref: WorldReleaseObservationRef,
    pub trace: crate::world_replay::PlaybackTransitionTrail,
    pub mutates_promoted_commit: bool,
    pub grants_dispatch_authority: bool,
    pub external_completion_proven: bool,
    pub non_claims: Vec<String>,
}

// r[impl molten.world_promotion.observation_commit]
pub fn plan_rollout_sighting_commit(
    request: &RolloutSightingCommitRequest,
) -> Result<RolloutSightingCommitPlan, Vec<RolloutIssue>> {
    let observation_ref = validate_sighting_request(request)?;
    let trace = build_sighting_trace(request, &observation_ref)?;
    Ok(RolloutSightingCommitPlan {
        parent_commit: request.reservation.candidate_head.clone(),
        successor_commit: request.successor_commit.clone(),
        observation_ref,
        trace,
        mutates_promoted_commit: false,
        grants_dispatch_authority: false,
        external_completion_proven: true,
        non_claims: sighting_non_claims(),
    })
}

fn validate_sighting_request(
    request: &RolloutSightingCommitRequest,
) -> Result<WorldReleaseObservationRef, Vec<RolloutIssue>> {
    let mut issues = Vec::with_capacity(MAX_WORLD_PROMOTION_DIAGNOSTICS);
    if request.attempt.reservation_ref != request.reservation.reservation_ref {
        issues.push(RolloutIssue::ObservationReservationMismatch);
    }
    if !reservation_can_record_sighting(request.reservation.state) {
        issues.push(RolloutIssue::ReservationNotCommitted);
    }
    if request.attempt.state != RolloutReleaseState::Acknowledged
        || !request.attempt.external_completion_proven
        || request.attempt.outcome != RolloutAttemptOutcome::Succeeded
    {
        issues.push(RolloutIssue::ObservationNotAcknowledged);
    }
    let observation_ref = request.attempt.observation_ref.clone();
    if observation_ref.is_none() {
        issues.push(RolloutIssue::ObservationReferenceMissing);
    }
    if request.successor_commit == request.reservation.candidate_head {
        issues.push(RolloutIssue::ObservationSuccessorUnchanged);
    }
    if !issues.is_empty() {
        issues.sort();
        issues.dedup();
        return Err(issues);
    }
    let observation_ref = observation_ref.ok_or_else(|| vec![RolloutIssue::ObservationReferenceMissing])?;
    debug_assert_eq!(request.attempt.reservation_ref, request.reservation.reservation_ref);
    debug_assert_ne!(request.successor_commit, request.reservation.candidate_head);
    Ok(observation_ref)
}

const fn reservation_can_record_sighting(state: RolloutReleaseState) -> bool {
    matches!(
        state,
        RolloutReleaseState::Committed
            | RolloutReleaseState::Claimed
            | RolloutReleaseState::Attempting
            | RolloutReleaseState::Observed
            | RolloutReleaseState::Acknowledged
            | RolloutReleaseState::Reconciled
    )
}

fn build_sighting_trace(
    request: &RolloutSightingCommitRequest,
    observation_ref: &WorldReleaseObservationRef,
) -> Result<crate::world_replay::PlaybackTransitionTrail, Vec<RolloutIssue>> {
    let profile = crate::world_replay::PlaybackProfile {
        kind: crate::world_replay::PlaybackProfileKind::Logical,
        profile_ref: request.logical_profile_ref.clone(),
        cohort_ref: None,
        snapshot_descriptor_ref: None,
    };
    let mut trace = crate::world_replay::PlaybackTransitionTrail {
        schema: crate::world_replay::WORLD_TRANSITION_TRACE_SCHEMA.to_string(),
        trace_ref: PLACEHOLDER_DIGEST.to_string(),
        initial_commit: request.reservation.candidate_head.clone(),
        profile: profile.clone(),
        steps: vec![sighting_step(request, observation_ref, profile.profile_ref)],
    };
    trace.trace_ref = crate::world_replay::identify_playback_transition_trace(&trace)
        .map_err(|_| vec![RolloutIssue::ObservationTraceInvalid])?;
    if !crate::world_replay::validate_playback_transition_trail(&trace, &crate::world_replay::PlaybackBounds::default())
        .is_empty()
    {
        return Err(vec![RolloutIssue::ObservationTraceInvalid]);
    }
    debug_assert_eq!(trace.steps.len(), 1);
    debug_assert!(trace.trace_ref.starts_with("blake3:"));
    Ok(trace)
}

fn sighting_step(
    request: &RolloutSightingCommitRequest,
    observation_ref: &WorldReleaseObservationRef,
    profile_ref: crate::world_commit::SnapshotProfileRef,
) -> crate::world_replay::PlaybackTransitionStep {
    crate::world_replay::PlaybackTransitionStep {
        position: OBSERVATION_TRANSITION_POSITION,
        expected_parent: request.reservation.candidate_head.clone(),
        input: crate::world_replay::PlaybackTransitionInput {
            kind: crate::world_replay::PlaybackTransitionInputKind::RecordedEffect,
            input_ref: observation_ref.as_str().to_string(),
            schema_ref: request.observation_schema_ref.clone(),
            length_bytes: request.observation_bytes,
        },
        profile_ref,
        expected_successor: request.successor_commit.clone(),
    }
}

fn sighting_non_claims() -> Vec<String> {
    let mut non_claims = rollout_non_claims();
    non_claims.push("an observation successor does not rewrite the promoted commit".to_string());
    non_claims.push("an observation successor does not grant dispatch authority".to_string());
    non_claims.push("a logical observation successor does not establish opaque replay equivalence".to_string());
    non_claims
}

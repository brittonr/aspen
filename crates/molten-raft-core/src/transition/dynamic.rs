//! Dynamic single-server (§4.1) Raft transitions for `live-raft-dynamic-v1`.
//!
//! Enforces:
//! - Current-term commit barrier before proposing membership changes,
//! - At-most-one uncommitted configuration entry in flight,
//! - Config-bound quorum rounds cancelling on append/truncation/snapshot,
//! - Snapshot-boundary + retained-log-suffix membership reconstruction,
//! - Removed-leader step-down on commit,
//! - Proven committed-removal `C_auth` advancement during disk-loss rebuild.
// r[impl molten.consensus.dynamic_membership_and_multiraft]

#[path = "dynamic/validate.rs"]
pub(super) mod checks;
#[path = "dynamic/sync.rs"]
pub(super) mod mirror;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Extra payload attached to [`ReplicaEvent::DynamicMessage`].
#[derive(Debug, Clone, Default)]
pub(crate) struct DynamicMessagePayload {
    pub config_entries: Vec<crate::reconfig::ConfigLogEntry>,
    pub snapshot_config: Option<crate::reconfig::SnapshotConfigBoundary>,
}

/// Whether `state` is a leader that has **committed** at least one entry in its own current term
/// (Raft dissertation §4.1; appending the election no-op alone is insufficient).
// r[impl molten.consensus.dynamic_membership_and_multiraft]
pub fn has_committed_in_current_term(state: &ReplicaState) -> bool {
    state.role == ReplicaRole::Leader
        && state.current_term > INITIAL_TERM
        && state.commit_index > INITIAL_COMMIT_INDEX
        && support::term_at(state, state.commit_index) == Some(state.current_term)
}

pub(super) struct ConfigChangeProposal {
    pub(super) request_ref: String,
    pub(super) change: crate::reconfig::ConfigChange,
    pub(super) config_ref: String,
}

#[derive(Clone, Copy)]
struct ConfigProposalRefs<'a> {
    request_ref: &'a str,
    config_ref: &'a str,
}

/// Propose a single-server Raft §4.1 membership change on a `live-raft-dynamic-v1` leader.
fn validate_config_change_preconditions(
    state: &ReplicaState,
    refs: ConfigProposalRefs<'_>,
) -> crate::denial::Result<()> {
    validation::ensure_running(state)?;
    validation::validate_content_ref(
        refs.request_ref,
        crate::denial::refs::FieldLabel("Raft config proposal request ref"),
    )?;
    validation::validate_content_ref(refs.config_ref, crate::denial::refs::FieldLabel("Raft dynamic config ref"))?;
    if !state.engine_profile.is_dynamic() {
        return Err(crate::denial::ReplicaError::Denied(
            "static live Raft profile forbids dynamic membership reconfiguration",
        ));
    }
    if !matches!(state.rejoin, ReplicaRejoin::Voter) || state.role != ReplicaRole::Leader {
        return Err(crate::denial::ReplicaError::Denied(
            "only a running dynamic Raft leader may propose membership changes",
        ));
    }
    if !has_committed_in_current_term(state) {
        return Err(crate::denial::ReplicaError::Denied(
            "dynamic Raft leader must commit an entry in its current term before proposing a membership change",
        ));
    }
    if uses_reserved_noop_ref(ProposalRefs {
        request_ref: refs.request_ref,
        command_ref: refs.config_ref,
        command_schema_ref: refs.config_ref,
    }) {
        return Err(crate::denial::ReplicaError::Denied("dynamic Raft config proposal uses a reserved ref"));
    }
    if state.log.len() >= state.profile.max_log_entries {
        return Err(crate::denial::ReplicaError::Denied("dynamic Raft log bound reached"));
    }
    debug_assert!(state.engine_profile.is_dynamic());
    debug_assert_eq!(state.role, ReplicaRole::Leader);
    Ok(())
}

pub(super) fn handle_propose_config_change(
    state: &ReplicaState,
    proposal: ConfigChangeProposal,
) -> crate::denial::Result<ReplicaTransition> {
    validate_config_change_preconditions(state, ConfigProposalRefs {
        request_ref: &proposal.request_ref,
        config_ref: &proposal.config_ref,
    })?;

    let mut next = state.clone();
    let index = support::last_log_index(&next)
        .checked_add(NEXT_LOG_INDEX_STEP)
        .ok_or(crate::denial::ReplicaError::Overflow("Raft config proposal log index overflow"))?;
    let commit_term = support::term_at(&next, next.commit_index).unwrap_or(INITIAL_TERM);
    let target_node = proposal.change.target_node().to_owned();
    let is_add_learner = matches!(proposal.change, crate::reconfig::ConfigChange::AddLearner(_));
    let dynamic = next
        .dynamic_membership
        .as_mut()
        .ok_or(crate::denial::ReplicaError::Denied("dynamic Raft replica lacks dynamic membership state"))?;
    dynamic
        .propose_with_barrier(crate::reconfig::ProposeConfigRequest {
            log_index: index,
            term: next.current_term,
            commit_index: next.commit_index,
            commit_term,
            change: proposal.change,
            next_config_ref: proposal.config_ref.clone(),
        })
        .map_err(reconfig_to_replica_error)?;

    let entry = ReplicatedEntry::config_change(ConfigChangeEntryInput {
        position: LogPosition {
            index,
            term: next.current_term,
        },
        request_ref: proposal.request_ref,
        config_ref: proposal.config_ref,
    });
    next.log.push(entry.clone());
    mirror::sync_state_from_dynamic(&mut next);
    if is_add_learner {
        next.next_index.insert(target_node, INITIAL_LOG_INDEX);
    }
    next.match_index.insert(next.node_id.clone(), index);

    let mut effects = vec![
        ReplicaEffect::PersistEntries {
            truncate_from: None,
            entries: vec![entry],
        },
        ReplicaEffect::FlushLog { through_index: index },
    ];
    let append_effects = support::append_effects_for_all(&next)?;
    let read_budget =
        next.profile.max_effects_per_step.saturating_sub(effects.len()).saturating_sub(append_effects.len());
    effects.extend(mirror::cancel_stale_reads(&mut next, read_budget));
    mirror::clear_stale_quorum_state(&mut next);
    effects.extend(append_effects);
    debug_assert_eq!(next.log.last().map(|item| item.index), Some(index));
    debug_assert!(effects.len() >= 2);
    finish(next, effects)
}

/// Handle a `live-raft-dynamic-v1` peer message carrying verified configuration payloads.
pub(super) fn handle_dynamic_message(
    state: &ReplicaState,
    envelope: ReplicaMessageEnvelope,
    config_entries: Vec<crate::reconfig::ConfigLogEntry>,
    snapshot_config: Option<crate::reconfig::SnapshotConfigBoundary>,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<ReplicaTransition> {
    if !state.engine_profile.is_dynamic() {
        return Err(crate::denial::ReplicaError::Denied("Raft message uses a substituted group binding"));
    }
    checks::validate_dynamic_message_payload(&envelope.message, &config_entries, snapshot_config.as_ref())?;
    handle_message_with_payload(
        state,
        envelope,
        DynamicMessagePayload {
            config_entries,
            snapshot_config,
        },
        identity,
    )
}

/// Advance a rebuilding dynamic member's authoritative committed configuration `C_auth` past a
/// removed voter ONLY upon verified quorum or snapshot-boundary proof of committed removal.
pub(super) fn handle_advance_rebuild_config(
    state: &ReplicaState,
    proof: crate::reconfig::CommittedRemovalProof,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<ReplicaTransition> {
    validation::ensure_running(state)?;
    if !state.engine_profile.is_dynamic() {
        return Err(crate::denial::ReplicaError::Denied(
            "static live Raft profile forbids dynamic membership reconfiguration",
        ));
    }
    if !matches!(state.rejoin, ReplicaRejoin::Rebuilding(_)) {
        return Err(crate::denial::ReplicaError::Denied("advancing C_auth requires a rebuilding dynamic Raft member"));
    }
    let mut transition = MessagePlan {
        next: state.clone(),
        effects: Vec::new(),
        persist_hard_state: false,
        identity,
        dynamic_payload: DynamicMessagePayload::default(),
    };
    let (new_c_auth, auth_voters) = {
        let dynamic = transition
            .next
            .dynamic_membership
            .as_ref()
            .ok_or(crate::denial::ReplicaError::Denied("dynamic Raft replica lacks dynamic membership state"))?;
        let new_c_auth = crate::reconfig::verify_committed_removal(
            dynamic.committed_config(),
            &proof,
            &crate::reconfig::RemovalProofContext {
                group_binding_ref: &transition.next.profile.group_binding_ref,
                fencing_epoch: transition.next.profile.fencing_epoch,
                min_safe_voters: dynamic.min_safe_voters(),
            },
            identity,
        )
        .map_err(reconfig_to_replica_error)?;
        let auth_voters = new_c_auth.voting_members();
        (new_c_auth, auth_voters)
    };
    if let Some(dynamic) = transition.next.dynamic_membership.as_mut() {
        dynamic.advance_authoritative_config(new_c_auth).map_err(reconfig_to_replica_error)?;
    }
    mirror::sync_state_from_dynamic(&mut transition.next);
    if let ReplicaRejoin::Rebuilding(rebuild) = &mut transition.next.rejoin
        && let RebuildPhase::Floor { reports, .. } = &mut rebuild.phase
    {
        reports.retain(|peer, _| auth_voters.contains(peer) && peer != &transition.next.node_id);
    }
    if diskloss::is_floor_complete(&transition.next) {
        diskloss::complete_floor(&mut transition)?;
    }
    debug_assert!(transition.next.engine_profile.is_dynamic());
    debug_assert!(!auth_voters.is_empty());
    finish_message(transition)
}

/// Map a [`crate::reconfig::ReconfigError`] into a deterministic [`crate::denial::ReplicaError`].
pub(super) fn reconfig_to_replica_error(error: crate::reconfig::ReconfigError) -> crate::denial::ReplicaError {
    match error {
        crate::reconfig::ReconfigError::CurrentTermCommitRequired { .. } => crate::denial::ReplicaError::Denied(
            "dynamic Raft leader must commit an entry in its current term before proposing a membership change",
        ),
        crate::reconfig::ReconfigError::PendingChangeInFlight { .. } => crate::denial::ReplicaError::Denied(
            "dynamic Raft allows at most one uncommitted configuration change in flight",
        ),
        crate::reconfig::ReconfigError::LearnerNotCaughtUp(_) => {
            crate::denial::ReplicaError::Denied("dynamic Raft learner must catch up before voter promotion")
        }
        crate::reconfig::ReconfigError::QuorumWouldDropBelowMinimum { .. } => crate::denial::ReplicaError::Denied(
            "dynamic Raft membership shrink would drop below minimum safe voting count",
        ),
        crate::reconfig::ReconfigError::NoEligibleLeaderWouldRemain => {
            crate::denial::ReplicaError::Denied("dynamic Raft membership requires at least one eligible full voter")
        }
        crate::reconfig::ReconfigError::UnprovenCommittedRemoval { .. } => crate::denial::ReplicaError::Denied(
            "cannot advance C_auth past removed voter without proven committed removal",
        ),
        crate::reconfig::ReconfigError::RemovedVoterStillPresent { .. } => {
            crate::denial::ReplicaError::Denied("committed removal proof still contains the removed voter")
        }
        crate::reconfig::ReconfigError::SnapshotBoundaryMismatch { .. } => {
            crate::denial::ReplicaError::Denied("dynamic Raft snapshot boundary verification failed")
        }
        crate::reconfig::ReconfigError::DuplicateConfigRef { .. } => {
            crate::denial::ReplicaError::Denied("dynamic Raft configuration ref must be distinct")
        }
        crate::reconfig::ReconfigError::InvalidConfigRef { .. } => {
            crate::denial::ReplicaError::Denied("dynamic Raft configuration ref is invalid")
        }
        crate::reconfig::ReconfigError::NonMonotonicConfigEpoch { .. } => {
            crate::denial::ReplicaError::Denied("dynamic Raft configuration epoch must advance monotonically")
        }
        crate::reconfig::ReconfigError::LogIndexNotMonotonic { .. } => {
            crate::denial::ReplicaError::Denied("dynamic Raft configuration log index must advance monotonically")
        }
        crate::reconfig::ReconfigError::ConfigPayloadMismatch { .. } => {
            crate::denial::ReplicaError::Denied("dynamic Raft configuration log payload mismatch")
        }
        crate::reconfig::ReconfigError::EpochOverflow => {
            crate::denial::ReplicaError::Overflow("dynamic Raft epoch overflow")
        }
        crate::reconfig::ReconfigError::InvalidNodeId { .. }
        | crate::reconfig::ReconfigError::InvalidMinimumVoters { .. }
        | crate::reconfig::ReconfigError::DuplicateInitialMember(_)
        | crate::reconfig::ReconfigError::AlreadyMember { .. }
        | crate::reconfig::ReconfigError::UnknownMember(_)
        | crate::reconfig::ReconfigError::NotLearner { .. }
        | crate::reconfig::ReconfigError::NotVoter { .. }
        | crate::reconfig::ReconfigError::VoterLimitExceeded { .. }
        | crate::reconfig::ReconfigError::LearnerLimitExceeded { .. }
        | crate::reconfig::ReconfigError::CommitIndexBeforePending { .. } => {
            crate::denial::ReplicaError::Denied("dynamic Raft membership reconfiguration denied")
        }
    }
}

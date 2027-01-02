//! Start admission: the profile, membership, and initial state a replica may start from.
//!
//! The `molten` shell checks the consistency-group binding and the fabric port cohort, then
//! composes these checks into a [`ReplicaStartPlan`].

mod boot;

pub use boot::*;

use crate::model::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The fabric ports a replica binds: transport, durable log, snapshot store, timer, entropy,
/// membership, and placement.
pub const REQUIRED_REPLICA_PORT_COUNT: usize = 7;
/// The fewest effects that hold one complete three-voter step; larger groups add one per peer
/// ([`StaticVoterCount::minimum_step_effects`]).
pub const MINIMUM_LIVE_REPLICA_STEP_EFFECTS: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaStartPlan {
    pub state: ReplicaState,
    pub service_id: String,
    pub application_manifest_ref: String,
    pub initial_effects: Vec<ReplicaEffect>,
    pub port_binding_refs: Vec<String>,
    /// Whether production admission admitted this plan, read from the decision receipt below.
    pub production_admitted: bool,
    /// The production-admission decision receipt the shell planned under.
    pub production_admission_ref: String,
}

/// The membership binding the consistency group admitted, with the static voter count its
/// engine profile binds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MembershipBinding<'a> {
    pub membership_ref: &'a str,
    pub config_epoch: u64,
    pub voter_count: StaticVoterCount,
}

/// The membership binding a `live-raft-dynamic-v1` group starts from.
// r[impl molten.consensus.dynamic_membership_and_multiraft]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DynamicMembershipBinding<'a> {
    pub config_ref: &'a str,
    pub config_epoch: u64,
    pub min_safe_voters: u32,
}

/// Initial role and learner-progress configuration for [`initial_state_with_role`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitialRoleConfig {
    pub member_role: MemberRole,
    pub learners: alloc::collections::BTreeMap<String, LearnerProgress>,
}

const PROFILE_REFS: usize = 11;

fn profile_refs(profile: &ReplicaProfile) -> [(&str, &'static str); PROFILE_REFS] {
    [
        (profile.profile_ref.as_str(), "live Raft profile ref"),
        (profile.group_binding_ref.as_str(), "live Raft group binding ref"),
        (profile.protocol_ref.as_str(), "live Raft protocol ref"),
        (profile.durable_log_ref.as_str(), "live Raft durable log ref"),
        (profile.snapshot_store_ref.as_str(), "live Raft snapshot store ref"),
        (profile.timer_profile_ref.as_str(), "live Raft timer profile ref"),
        (profile.entropy_profile_ref.as_str(), "live Raft entropy profile ref"),
        (profile.placement_ref.as_str(), "live Raft placement ref"),
        (profile.fencing_ref.as_str(), "live Raft fencing ref"),
        (profile.supervision_ref.as_str(), "live Raft supervision ref"),
        (profile.resource_profile_ref.as_str(), "live Raft resource profile ref"),
    ]
}

/// Admit a replica profile for a group of `voter_count` static voters.
// r[impl molten.consensus.live_raft_static_voter_counts]
pub fn validate_profile(profile: &ReplicaProfile, voter_count: StaticVoterCount) -> crate::denial::Result<()> {
    validate_profile_for_engine(profile, EngineProfile::Static(voter_count), voter_count.voters())
}

/// Admit a replica profile for `live-raft-dynamic-v1` with `initial_voting_count` voting members.
// r[impl molten.consensus.dynamic_membership_and_multiraft]
pub fn validate_dynamic_profile(profile: &ReplicaProfile, initial_voting_count: u32) -> crate::denial::Result<()> {
    if !EngineProfile::Dynamic.admits_voting_count(initial_voting_count) {
        return Err(crate::denial::ReplicaError::Denied("dynamic Raft voting count is outside the admitted range"));
    }
    validate_profile_for_engine(profile, EngineProfile::Dynamic, initial_voting_count)
}

fn validate_profile_for_engine(
    profile: &ReplicaProfile,
    engine_profile: EngineProfile,
    voting_count: u32,
) -> crate::denial::Result<()> {
    for (reference, label) in profile_refs(profile) {
        crate::denial::refs::validate_labelled_content_ref(reference, crate::denial::refs::FieldLabel(label))?;
    }
    if profile.service_generation == 0 || profile.fencing_epoch == 0 {
        return Err(crate::denial::ReplicaError::Denied("live Raft generation and fencing epoch must be positive"));
    }
    if profile.heartbeat_ticks == 0
        || profile.election_min_ticks <= profile.heartbeat_ticks
        || profile.election_max_ticks < profile.election_min_ticks
    {
        return Err(crate::denial::ReplicaError::Denied(
            "live Raft timer bounds require heartbeat < election minimum <= election maximum",
        ));
    }
    if profile.max_log_entries == 0 || profile.max_log_entries > MAX_REPLICA_LOG_ENTRIES {
        return Err(crate::denial::ReplicaError::Denied("live Raft log-entry bound is outside the admitted range"));
    }
    validate_retention_bounds(profile)?;
    if profile.max_message_entries == 0 || profile.max_message_entries > MAX_REPLICA_MESSAGE_ENTRIES {
        return Err(crate::denial::ReplicaError::Denied("live Raft message-entry bound is outside the admitted range"));
    }
    if profile.max_effects_per_step < engine_profile.minimum_step_effects(voting_count)
        || profile.max_effects_per_step > MAX_REPLICA_EFFECTS
    {
        return Err(crate::denial::ReplicaError::Denied(
            "live Raft effect bound cannot admit a complete static-replica step",
        ));
    }
    debug_assert!(profile.election_min_ticks > profile.heartbeat_ticks);
    debug_assert!(profile.max_log_entries <= MAX_REPLICA_LOG_ENTRIES);
    Ok(())
}

/// The snapshot threshold must leave room below the log bound for entries that are not yet applied,
/// and the duplicate-request window must be positive and no wider than the largest admitted log.
// r[impl molten.consensus.snapshot_threshold]
// r[impl molten.consensus.bounded_request_dedup]
pub fn validate_retention_bounds(profile: &ReplicaProfile) -> crate::denial::Result<()> {
    if profile.snapshot_threshold_entries == 0 || profile.snapshot_threshold_entries >= profile.max_log_entries {
        return Err(crate::denial::ReplicaError::Denied(
            "live Raft snapshot threshold must be positive and below the log-entry bound",
        ));
    }
    let maximum_window = u64::try_from(MAX_REPLICA_LOG_ENTRIES).map_err(|_| {
        crate::denial::ReplicaError::Overflow("live Raft log-entry bound exceeds duplicate-request index range")
    })?;
    if profile.request_retention_entries == 0 || profile.request_retention_entries > maximum_window {
        return Err(crate::denial::ReplicaError::Denied(
            "live Raft duplicate-request window is outside the admitted range",
        ));
    }
    Ok(())
}

/// Admit the static membership a node starts in; returns it with its voters sorted.
pub fn validate_membership(
    node_id: &str,
    mut membership: StaticMembership,
    binding: &MembershipBinding<'_>,
) -> crate::denial::Result<StaticMembership> {
    crate::denial::refs::validate_identifier(node_id, crate::denial::refs::FieldLabel("live Raft node id"))?;
    crate::denial::refs::validate_labelled_content_ref(
        &membership.membership_ref,
        crate::denial::refs::FieldLabel("live Raft membership ref"),
    )?;
    if membership.membership_ref != binding.membership_ref || membership.config_epoch != binding.config_epoch {
        return Err(crate::denial::ReplicaError::Denied("live Raft membership ref or configuration epoch is stale"));
    }
    // r[impl molten.consensus.live_raft_static_voter_counts]
    if membership.voters.len() != binding.voter_count.voter_total() {
        return Err(crate::denial::ReplicaError::VoterCount {
            required: binding.voter_count.voter_total(),
        });
    }
    let mut unique = alloc::collections::BTreeSet::new();
    for voter in &membership.voters {
        crate::denial::refs::validate_identifier(voter, crate::denial::refs::FieldLabel("live Raft voter id"))?;
        if !unique.insert(voter.as_str()) {
            return Err(crate::denial::ReplicaError::Denied("live Raft membership contains a duplicate voter"));
        }
    }
    if !unique.contains(node_id) {
        return Err(crate::denial::ReplicaError::Denied(
            "live Raft node is absent from the admitted static membership",
        ));
    }
    membership.voters.sort();
    debug_assert_eq!(membership.voters.len(), binding.voter_count.voter_total());
    debug_assert!(membership.voters.iter().any(|voter| voter == node_id));
    Ok(membership)
}

/// Admit an initial `live-raft-dynamic-v1` [`crate::reconfig::MembershipConfig`].
// r[impl molten.consensus.dynamic_membership_and_multiraft]
pub fn validate_dynamic_membership(
    node_id: &str,
    config: crate::reconfig::MembershipConfig,
    binding: &DynamicMembershipBinding<'_>,
) -> crate::denial::Result<crate::reconfig::MembershipConfig> {
    crate::denial::refs::validate_identifier(node_id, crate::denial::refs::FieldLabel("live Raft node id"))?;
    crate::denial::refs::validate_labelled_content_ref(
        &config.config_ref,
        crate::denial::refs::FieldLabel("live Raft dynamic config ref"),
    )?;
    if config.config_ref != binding.config_ref || config.config_epoch != binding.config_epoch {
        return Err(crate::denial::ReplicaError::Denied("live Raft membership ref or configuration epoch is stale"));
    }
    let dynamic = crate::reconfig::DynamicMembershipState::from_config(config, binding.min_safe_voters)
        .map_err(|_| crate::denial::ReplicaError::Denied("dynamic Raft initial membership violates §4.1 invariants"))?;
    if dynamic.role_of(node_id).is_none() {
        return Err(crate::denial::ReplicaError::Denied(
            "live Raft node is absent from the admitted dynamic membership",
        ));
    }
    Ok(dynamic.active_config().clone())
}

//! Initial replica state and startup effect construction for static and dynamic Raft groups.

use crate::model::*;

/// The state a node starts in: a running follower voter at the initial term with an empty log.
pub fn initial_state(
    node_id: alloc::string::String,
    membership: StaticMembership,
    profile: ReplicaProfile,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<ReplicaState> {
    initial_state_with_role(
        node_id,
        membership,
        profile,
        super::InitialRoleConfig {
            member_role: MemberRole::Voter,
            learners: alloc::collections::BTreeMap::new(),
        },
        identity,
    )
}

/// The state a node starts in with an explicit [`MemberRole`] (`Voter`, `Learner`, or `Witness`)
/// and optional non-voting learner replication table.
pub fn initial_state_with_role(
    node_id: alloc::string::String,
    membership: StaticMembership,
    profile: ReplicaProfile,
    role_config: super::InitialRoleConfig,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<ReplicaState> {
    let super::InitialRoleConfig { member_role, learners } = role_config;
    let active_election_timer_ref = identity.election_timer_ref(&crate::identity::ElectionTimer {
        group_binding_ref: &profile.group_binding_ref,
        node_id: &node_id,
        service_generation: profile.service_generation,
        term: INITIAL_TERM,
        sequence: INITIAL_ELECTION_TIMER_SEQUENCE,
    })?;
    let engine_profile = EngineProfile::Static(membership.voter_count().unwrap_or(StaticVoterCount::Three));
    debug_assert!(!active_election_timer_ref.is_empty());
    debug_assert!(!node_id.is_empty());
    Ok(ReplicaState {
        profile,
        engine_profile,
        node_id,
        membership,
        dynamic_membership: None,
        member_role,
        learners,
        role: ReplicaRole::Follower,
        lifecycle: ReplicaLifecycle::Running,
        rejoin: ReplicaRejoin::Voter,
        current_term: INITIAL_TERM,
        election_timer_sequence: INITIAL_ELECTION_TIMER_SEQUENCE,
        active_election_timer_ref,
        voted_for: None,
        leader_id: None,
        log: alloc::vec::Vec::new(),
        commit_index: INITIAL_COMMIT_INDEX,
        last_applied: INITIAL_COMMIT_INDEX,
        snapshot: None,
        completed_requests: alloc::collections::BTreeMap::new(),
        pending_reads: alloc::collections::BTreeMap::new(),
        votes_received: alloc::collections::BTreeSet::new(),
        next_index: alloc::collections::BTreeMap::new(),
        match_index: alloc::collections::BTreeMap::new(),
        quorum_confirmed_term: None,
        quorum_contact: None,
        is_leader_contact_fresh: false,
        pre_vote: None,
    })
}

/// The first step a started replica executes: persist the initial hard state, arm its timer.
pub fn initial_effects(state: &ReplicaState) -> crate::denial::Result<alloc::vec::Vec<ReplicaEffect>> {
    let effects = alloc::vec![
        ReplicaEffect::PersistHardState {
            term: INITIAL_TERM,
            voted_for: None,
            is_recovery_required: false,
        },
        ReplicaEffect::ArmElectionTimer {
            timer_ref: state.active_election_timer_ref.clone(),
        },
    ];
    if effects.len() > state.profile.max_effects_per_step {
        return Err(crate::denial::ReplicaError::Denied("live Raft startup exceeds its admitted effect bound"));
    }
    Ok(effects)
}

/// The state a `live-raft-dynamic-v1` node starts in: a running follower bound to `config`.
// r[impl molten.consensus.dynamic_membership_and_multiraft]
pub fn initial_dynamic_state(
    node_id: alloc::string::String,
    config: crate::reconfig::MembershipConfig,
    min_safe_voters: u32,
    profile: ReplicaProfile,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<ReplicaState> {
    let dynamic = crate::reconfig::DynamicMembershipState::from_config(config, min_safe_voters)
        .map_err(|_| crate::denial::ReplicaError::Denied("dynamic Raft initial membership violates §4.1 invariants"))?;
    let member_role = dynamic
        .role_of(&node_id)
        .ok_or(crate::denial::ReplicaError::Denied("live Raft node is absent from the admitted dynamic membership"))?;
    let membership = dynamic.active_config().to_static_membership();
    let learners = dynamic.learner_tracker().progress.clone();
    let mut state = initial_state_with_role(
        node_id,
        membership,
        profile,
        super::InitialRoleConfig { member_role, learners },
        identity,
    )?;
    state.engine_profile = EngineProfile::Dynamic;
    state.dynamic_membership = Some(dynamic);
    Ok(state)
}

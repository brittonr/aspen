//! Group profile construction, registration validation, and canonical config-ref derivation
//! for [`super::MultiRaftNodeHost`].
// r[impl molten.consensus.dynamic_membership_and_multiraft]
// r[impl molten.consensus.live_raft_static_voter_counts]

use std::collections::BTreeSet;

use molten_raft_core::admission::DynamicMembershipBinding;
use molten_raft_core::admission::MembershipBinding;
use molten_raft_core::admission::initial_dynamic_state;
use molten_raft_core::admission::initial_state;
use molten_raft_core::admission::validate_dynamic_membership;
use molten_raft_core::admission::validate_dynamic_profile;
use molten_raft_core::admission::validate_membership;
use molten_raft_core::admission::validate_profile;
use molten_raft_core::model::MAX_REPLICA_LOG_ENTRIES;
use molten_raft_core::model::MAX_REPLICA_MESSAGE_ENTRIES;
use molten_raft_core::model::RaftEngineProfile;
use molten_raft_core::model::ReplicaProfile;
use molten_raft_core::model::ReplicaState;
use molten_raft_core::model::StaticMembership;
use molten_raft_core::reconfig::ConfigChange;
use molten_raft_core::reconfig::MembershipConfig;
use molten_raft_core::reconfig::MembershipConfigIdentity as _;

use super::types::MultiRaftGroupConfig;
use super::types::MultiRaftRuntimeError;
use super::types::ScopedWireFrame;
use crate::identity::MoltenRaftIdentity;
use crate::identity::content_ref_bytes;
use crate::identity::labeled_ref;
use crate::node::RuntimeError;

const MULTIRAFT_EFFECT_LIMIT: usize = 64;
const MULTIRAFT_HEARTBEAT_TICKS: u64 = 2;
const MULTIRAFT_ELECTION_MIN_TICKS: u64 = 6;
const MULTIRAFT_ELECTION_MAX_TICKS: u64 = 12;
const MULTIRAFT_REQUEST_RETENTION: u64 = 2_048;

/// Validate and build the initial [`ReplicaState`] for either a static or dynamic group.
pub(super) fn build_initial_group_state(
    cfg: &MultiRaftGroupConfig,
    identity: &MoltenRaftIdentity,
) -> Result<(ReplicaState, Option<MembershipConfig>), MultiRaftRuntimeError> {
    let profile = build_replica_profile(cfg);
    match cfg.routing_key.profile {
        RaftEngineProfile::Static(voter_count) => {
            if !cfg.initial_learners.is_empty() {
                return Err(MultiRaftRuntimeError::StaticProfileForbidsDynamicOp {
                    group_id: cfg.routing_key.group_id,
                    profile: cfg.routing_key.profile,
                });
            }
            validate_profile(&profile, voter_count)?;
            let voters: Vec<String> = cfg.initial_voters.iter().cloned().collect();
            let membership_ref = labeled_ref("molten-raft-membership", &voters.join(","));
            let binding = MembershipBinding {
                membership_ref: &membership_ref,
                config_epoch: 1,
                voter_count,
            };
            let membership = validate_membership(
                &cfg.node_id,
                StaticMembership {
                    membership_ref: membership_ref.clone(),
                    config_epoch: 1,
                    voters,
                },
                &binding,
            )?;
            let state = initial_state(cfg.node_id.clone(), membership, profile, identity)?;
            Ok((state, None))
        }
        RaftEngineProfile::Dynamic => {
            let initial_voter_count = u32::try_from(cfg.initial_voters.len())
                .map_err(|_| MultiRaftRuntimeError::InvalidGroupConfig("initial voter count exceeds u32".to_owned()))?;
            validate_dynamic_profile(&profile, initial_voter_count)?;
            let mut config = MembershipConfig {
                config_epoch: 1,
                config_ref: String::new(),
                voters: cfg.initial_voters.clone(),
                witnesses: BTreeSet::new(),
                learners: cfg.initial_learners.clone(),
            };
            let initial_config_ref = identity
                .membership_config_ref(&config)
                .map_err(|err| RuntimeError::Config(format!("derive initial config_ref: {err:?}")))?;
            config.config_ref = initial_config_ref.clone();
            let binding = DynamicMembershipBinding {
                config_ref: &initial_config_ref,
                config_epoch: 1,
                min_safe_voters: cfg.min_safe_voters,
            };
            let admitted = validate_dynamic_membership(&cfg.node_id, config, &binding)?;
            let state =
                initial_dynamic_state(cfg.node_id.clone(), admitted.clone(), cfg.min_safe_voters, profile, identity)?;
            Ok((state, Some(admitted)))
        }
    }
}

/// Derive the canonical packed-Preserves BLAKE3 `config_ref` for the next §4.1 config change.
pub(super) fn derive_next_config_ref(
    identity: &MoltenRaftIdentity,
    state: &ReplicaState,
    change: &ConfigChange,
) -> Result<String, MultiRaftRuntimeError> {
    let dynamic = state.dynamic_membership.as_ref().ok_or_else(|| {
        MultiRaftRuntimeError::InvalidGroupConfig("dynamic group missing dynamic membership state".to_owned())
    })?;
    let mut preview = dynamic.active_config().clone();
    preview.config_epoch = preview.config_epoch.saturating_add(1);
    match change {
        ConfigChange::AddLearner(id) => {
            preview.learners.insert(id.clone());
        }
        ConfigChange::PromoteVoter(id) => {
            preview.learners.remove(id);
            preview.voters.insert(id.clone());
        }
        ConfigChange::RemoveVoter(id) => {
            preview.voters.remove(id);
            preview.witnesses.remove(id);
        }
        ConfigChange::DemoteToLearner(id) => {
            preview.voters.remove(id);
            preview.learners.insert(id.clone());
        }
        ConfigChange::RemoveMember(id) => {
            preview.voters.remove(id);
            preview.witnesses.remove(id);
            preview.learners.remove(id);
        }
    }
    identity
        .membership_config_ref(&preview)
        .map_err(|err| RuntimeError::Config(format!("derive next config_ref: {err:?}")).into())
}

/// Validate an inbound [`ScopedWireFrame`] fail-closed against the target group's
/// `(group_id, profile_id, generation)`, `group_binding_ref`, and BLAKE3 payload digests.
// r[impl molten.consensus.dynamic_membership_and_multiraft]
// r[impl molten.consensus.live_raft_static_voter_counts]
pub(super) fn validate_scoped_frame_ingress(
    expected_key: molten_raft_core::multiraft::MultiRaftRoutingKey,
    expected_binding: &str,
    frame: &ScopedWireFrame,
) -> Result<(), MultiRaftRuntimeError> {
    let group_id = frame.routing_key.group_id;
    if frame.routing_key.profile != expected_key.profile {
        return Err(MultiRaftRuntimeError::MixedProfileDenied {
            group_id,
            expected: expected_key.profile,
            actual: frame.routing_key.profile,
        });
    }
    if frame.routing_key.generation != expected_key.generation
        || frame.envelope.service_generation != expected_key.generation
    {
        return Err(MultiRaftRuntimeError::CrossGenerationDenied {
            group_id,
            expected: expected_key.generation,
            actual: frame.routing_key.generation,
        });
    }
    if frame.envelope.group_binding_ref != expected_binding {
        return Err(MultiRaftRuntimeError::CrossGroupFrameDenied {
            expected_group: group_id,
            expected_binding: expected_binding.to_owned(),
            actual_binding: frame.envelope.group_binding_ref.clone(),
        });
    }
    for (command_ref, bytes) in &frame.command_payloads {
        let actual_ref = content_ref_bytes(bytes);
        if &actual_ref != command_ref {
            return Err(MultiRaftRuntimeError::PayloadDigestMismatch {
                command_ref: command_ref.clone(),
                actual_ref,
            });
        }
    }
    Ok(())
}

fn build_replica_profile(cfg: &MultiRaftGroupConfig) -> ReplicaProfile {
    let group_label = format!("{}:{}", cfg.routing_key.redb_table_namespace(), cfg.group_name);
    ReplicaProfile {
        profile_ref: labeled_ref("profile", &group_label),
        group_binding_ref: labeled_ref("molten-raft-group", &group_label),
        service_generation: cfg.routing_key.generation,
        protocol_ref: labeled_ref("protocol", cfg.routing_key.profile_id()),
        durable_log_ref: labeled_ref("durable-log", &format!("{group_label}:{}", cfg.node_id)),
        snapshot_store_ref: labeled_ref("snapshot-store", &format!("{group_label}:{}", cfg.node_id)),
        timer_profile_ref: labeled_ref("timer", &group_label),
        entropy_profile_ref: labeled_ref("entropy", &format!("{group_label}:{}", cfg.node_id)),
        placement_ref: labeled_ref("placement", &format!("{group_label}:{}", cfg.node_id)),
        fencing_ref: labeled_ref("fencing", &group_label),
        supervision_ref: labeled_ref("supervision", &group_label),
        resource_profile_ref: labeled_ref("resource", &group_label),
        fencing_epoch: cfg.fencing_epoch.max(1),
        heartbeat_ticks: MULTIRAFT_HEARTBEAT_TICKS,
        election_min_ticks: MULTIRAFT_ELECTION_MIN_TICKS,
        election_max_ticks: MULTIRAFT_ELECTION_MAX_TICKS,
        max_log_entries: MAX_REPLICA_LOG_ENTRIES,
        snapshot_threshold_entries: cfg.snapshot_threshold.clamp(1, MAX_REPLICA_LOG_ENTRIES.saturating_sub(1)),
        request_retention_entries: MULTIRAFT_REQUEST_RETENTION,
        max_message_entries: MAX_REPLICA_MESSAGE_ENTRIES,
        max_effects_per_step: MULTIRAFT_EFFECT_LIMIT,
    }
}

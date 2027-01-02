//! Negative control helpers (premature reconfig, unauthorized capability, zero-term & stale-term
//! AppendEntries) for dynamic Raft reconfiguration tests.

use super::super::support::*;

pub(super) struct NegativeControlSummary {
    pub(super) is_premature_denied: bool,
    pub(super) is_unauth_denied: bool,
    pub(super) is_zero_term_denied: bool,
    pub(super) is_rejected_stale: bool,
}

fn append_entries_frame(
    group_id: molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId,
    group_binding_ref: String,
    term: u64,
) -> TestResult<molten_raft_runtime::ScopedWireFrame> {
    let routing_key = molten_raft_runtime::molten_raft_core::multiraft::GroupRoutingKey::new(
        group_id,
        molten_raft_runtime::molten_raft_core::model::EngineProfile::Dynamic,
        1,
    )
    .map_err(|e| e.to_string())?;
    debug_assert_eq!(routing_key.group_id, group_id);
    debug_assert!(!group_binding_ref.is_empty());
    Ok(molten_raft_runtime::ScopedWireFrame {
        routing_key,
        envelope: molten_raft_runtime::molten_raft_core::model::ReplicaMessageEnvelope {
            group_binding_ref,
            service_generation: 1,
            from: NODE_B.to_owned(),
            to: NODE_A.to_owned(),
            message: molten_raft_runtime::molten_raft_core::model::Message::AppendEntries {
                term,
                leader_id: NODE_B.to_owned(),
                prev_log_index: 0,
                prev_log_term: 0,
                entries: Vec::new(),
                leader_commit: 0,
                config_epoch: 1,
                fencing_epoch: 1,
            },
        },
        command_payloads: std::collections::BTreeMap::new(),
        config_entries: Vec::new(),
        snapshot_config: None,
        snapshot_bytes: None,
    })
}

pub(super) fn verify_initial_negative_controls(
    hosts: &mut std::collections::BTreeMap<String, molten_raft_runtime::GroupClusterManager>,
    group_id: molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId,
    auth: &molten_raft_runtime::ReconfigAuthorization,
) -> TestResult<NegativeControlSummary> {
    elect_leader(hosts, group_id, NODE_A, false)?;
    let premature = hosts.get_mut(NODE_A).ok_or("missing A")?.propose_reconfig(
        group_id,
        molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("req"), "premature"),
        molten_raft_runtime::molten_raft_core::reconfig::ConfigChange::AddLearner(NODE_D.to_owned()),
        auth,
    );
    let is_premature_denied = matches!(
        premature,
        Err(molten_raft_runtime::GroupHostError::Router(
            molten_raft_runtime::molten_raft_core::multiraft::GroupRouterError::Replica(
                molten_raft_runtime::molten_raft_core::denial::ReplicaError::Denied(
                    "dynamic Raft leader must commit an entry in its current term before proposing a membership change"
                )
            )
        ))
    );
    assert!(is_premature_denied, "expected current-term commit barrier denial, got {premature:?}");

    let bad_auth = molten_raft_runtime::ReconfigAuthorization {
        actor_id: "rogue-op".to_owned(),
        capability_ref: molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("reconfig-cap"), "wrong"),
        authorized_group_id: molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId::Vault,
    };
    let unauth = hosts.get_mut(NODE_A).ok_or("missing A")?.propose_reconfig(
        group_id,
        molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("req"), "unauth"),
        molten_raft_runtime::molten_raft_core::reconfig::ConfigChange::AddLearner(NODE_D.to_owned()),
        &bad_auth,
    );
    let is_unauth_denied = matches!(unauth, Err(molten_raft_runtime::GroupHostError::UnauthorizedReconfig { .. }));
    assert!(is_unauth_denied, "expected UnauthorizedReconfig, got {unauth:?}");

    super::step_heartbeat(hosts, group_id, NODE_A)?;
    let cmd = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .propose_command(
            group_id,
            molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("req"), "cmd-1"),
            b"payload-c3".to_vec(),
        )
        .map_err(|e| e.to_string())?;
    deliver_all(hosts, cmd.outbound_frames)?;
    super::step_heartbeat(hosts, group_id, NODE_A)?;

    let (is_zero_term_denied, is_rejected_stale) = verify_zero_and_stale_term_appends(hosts, group_id)?;
    Ok(NegativeControlSummary {
        is_premature_denied,
        is_unauth_denied,
        is_zero_term_denied,
        is_rejected_stale,
    })
}

fn verify_zero_and_stale_term_appends(
    hosts: &mut std::collections::BTreeMap<String, molten_raft_runtime::GroupClusterManager>,
    group_id: molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId,
) -> TestResult<(bool, bool)> {
    let binding = hosts
        .get(NODE_A)
        .and_then(|h| h.group_state(group_id))
        .ok_or("missing A state")?
        .profile
        .group_binding_ref
        .clone();
    let zero_term_res = hosts.get_mut(NODE_A).ok_or("missing A")?.deliver_scoped_frame(append_entries_frame(
        group_id,
        binding.clone(),
        0,
    )?);
    let is_zero_term_denied = matches!(
        zero_term_res,
        Err(molten_raft_runtime::GroupHostError::Router(
            molten_raft_runtime::molten_raft_core::multiraft::GroupRouterError::Replica(
                molten_raft_runtime::molten_raft_core::denial::ReplicaError::Denied(
                    "Raft protocol message cannot use term zero"
                )
            )
        ))
    );
    assert!(is_zero_term_denied, "expected term-zero denial, got {zero_term_res:?}");

    let xfer_ab = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .step_group(group_id, molten_raft_runtime::molten_raft_core::model::ReplicaEvent::TransferLeadership {
            target_id: NODE_B.to_owned(),
        })
        .map_err(|e| e.to_string())?;
    deliver_all(hosts, xfer_ab.outbound_frames)?;
    super::step_heartbeat(hosts, group_id, NODE_B)?;
    let xfer_ba = hosts
        .get_mut(NODE_B)
        .ok_or("missing B")?
        .step_group(group_id, molten_raft_runtime::molten_raft_core::model::ReplicaEvent::TransferLeadership {
            target_id: NODE_A.to_owned(),
        })
        .map_err(|e| e.to_string())?;
    deliver_all(hosts, xfer_ba.outbound_frames)?;
    super::step_heartbeat(hosts, group_id, NODE_A)?;

    let current_state = hosts.get(NODE_A).and_then(|h| h.group_state(group_id)).ok_or("missing A state")?;
    let term_before = current_state.current_term;
    assert!(term_before >= 2, "expected term >= 2 after leadership transfer, got {term_before}");
    let log_len_before = current_state.log.len();
    let stale_reply = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .deliver_scoped_frame(append_entries_frame(group_id, binding, 1)?)
        .map_err(|e| e.to_string())?;
    let is_rejected_stale = stale_reply.outbound_frames.iter().any(
        |f| matches!(f.envelope.message, molten_raft_runtime::molten_raft_core::model::Message::AppendResponse { success: false, term, .. } if term == term_before),
    );
    assert!(is_rejected_stale, "stale-term AppendEntries must receive success=false at current term");
    let after_stale = hosts.get(NODE_A).and_then(|h| h.group_state(group_id)).ok_or("missing A state")?;
    assert_eq!(after_stale.log.len(), log_len_before);
    assert_eq!(after_stale.current_term, term_before);
    Ok((is_zero_term_denied, is_rejected_stale))
}

pub(super) fn verify_restart_and_lease_denial(
    hosts: &mut std::collections::BTreeMap<String, molten_raft_runtime::GroupClusterManager>,
    group_id: molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId,
    dir_d: &tempfile::TempDir,
) -> TestResult<(u64, u64, bool)> {
    let expected_d_epoch =
        hosts.get(NODE_D).and_then(|h| h.group_state(group_id)).ok_or("missing D")?.membership.config_epoch;
    let _ = hosts.remove(NODE_D);
    let mut recovered_d = molten_raft_runtime::GroupClusterManager::new(
        molten_raft_runtime::GroupRedbStore::open(dir_d.path()).map_err(|e| e.to_string())?,
    );
    let summary_d = recovered_d
        .register_group(dynamic_config(group_id, NODE_D, &[NODE_A, NODE_B, NODE_C], &[NODE_D])?)
        .map_err(|e| e.to_string())?;
    assert_eq!(summary_d.config_epoch, expected_d_epoch);

    let lease_err = hosts.get_mut(NODE_A).ok_or("missing A")?.read_index(
        group_id,
        molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("r"), "lease"),
        molten_raft_runtime::molten_raft_core::model::ReadMode::Lease,
    );
    let is_lease_denied = matches!(
        lease_err,
        Err(molten_raft_runtime::GroupHostError::UnsupportedReadMode {
            mode: molten_raft_runtime::molten_raft_core::model::ReadMode::Lease,
            ..
        })
    );
    assert!(is_lease_denied, "expected UnsupportedReadMode(Lease), got {lease_err:?}");
    Ok((summary_d.config_epoch, expected_d_epoch, is_lease_denied))
}

pub(super) fn scale_four_to_five_and_down_to_three(
    hosts: &mut std::collections::BTreeMap<String, molten_raft_runtime::GroupClusterManager>,
    group_id: molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId,
) -> TestResult<[String; 4]> {
    let r_add_e = super::commit_reconfig(
        hosts,
        group_id,
        "add-e",
        molten_raft_runtime::molten_raft_core::reconfig::ConfigChange::AddLearner(NODE_E.to_owned()),
    )?;
    let host_e = molten_raft_runtime::GroupClusterManager::in_memory().map_err(|e| e.to_string())?;
    super::onboard_learner_with_snapshot(
        hosts,
        &super::LearnerOnboard {
            group_id,
            learner_id: NODE_E,
            voters: &[NODE_A, NODE_B, NODE_C, NODE_D],
            snap_bytes: b"snap-c3-v2",
            check_tamper: false,
        },
        host_e,
    )?;
    let r_prom_e = super::commit_reconfig(
        hosts,
        group_id,
        "prom-e",
        molten_raft_runtime::molten_raft_core::reconfig::ConfigChange::PromoteVoter(NODE_E.to_owned()),
    )?;
    assert_eq!(r_prom_e.voters.len(), 5);
    let r_rem_e = super::commit_reconfig(
        hosts,
        group_id,
        "rem-e",
        molten_raft_runtime::molten_raft_core::reconfig::ConfigChange::RemoveVoter(NODE_E.to_owned()),
    )?;
    assert_eq!(r_rem_e.voters.len(), 4);
    let r_rem_d = super::commit_reconfig(
        hosts,
        group_id,
        "rem-d",
        molten_raft_runtime::molten_raft_core::reconfig::ConfigChange::RemoveVoter(NODE_D.to_owned()),
    )?;
    assert_eq!(r_rem_d.voters.len(), 3);
    Ok([
        r_add_e.config_ref,
        r_prom_e.config_ref,
        r_rem_e.config_ref,
        r_rem_d.config_ref,
    ])
}

//! Dynamic `live-raft-dynamic-v1` `3 -> 4 -> 5 -> 4 -> 3` reconfiguration, snapshot+suffix
//! durable Redb recovery, stale-term rejection, mixed-profile refusal, and single-member
//! disk-loss rebuild with proven committed removal vs unproven subset denial.

// r[verify molten.consensus.live_raft_static_voter_counts]
// r[verify molten.consensus.dynamic_membership_and_multiraft]

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use molten_raft_runtime::MoltenRaftIdentity;
use molten_raft_runtime::MultiRaftNodeHost;
use molten_raft_runtime::MultiRaftRedbStore;
use molten_raft_runtime::MultiRaftRuntimeError;
use molten_raft_runtime::ReconfigAuthorization;
use molten_raft_runtime::ScopedWireFrame;
use molten_raft_runtime::labeled_ref;
use molten_raft_runtime::molten_raft_core::denial::ReplicaError;
use molten_raft_runtime::molten_raft_core::model::Message;
use molten_raft_runtime::molten_raft_core::model::RaftEngineProfile;
use molten_raft_runtime::molten_raft_core::model::ReadMode;
use molten_raft_runtime::molten_raft_core::model::Rebuild;
use molten_raft_runtime::molten_raft_core::model::RebuildCause;
use molten_raft_runtime::molten_raft_core::model::RebuildPhase;
use molten_raft_runtime::molten_raft_core::model::ReplicaEvent;
use molten_raft_runtime::molten_raft_core::model::ReplicaMessageEnvelope;
use molten_raft_runtime::molten_raft_core::model::ReplicaRejoin;
use molten_raft_runtime::molten_raft_core::model::StaticVoterCount;
use molten_raft_runtime::molten_raft_core::multiraft::MultiRaftError;
use molten_raft_runtime::molten_raft_core::multiraft::MultiRaftGroupId;
use molten_raft_runtime::molten_raft_core::multiraft::MultiRaftRoutingKey;
use molten_raft_runtime::molten_raft_core::reconfig::CommittedRemovalAttestation;
use molten_raft_runtime::molten_raft_core::reconfig::CommittedRemovalProof;
use molten_raft_runtime::molten_raft_core::reconfig::ConfigChange;
use molten_raft_runtime::molten_raft_core::reconfig::ConfigLogEntry;
use molten_raft_runtime::molten_raft_core::reconfig::MembershipConfig;
use molten_raft_runtime::molten_raft_core::transition::apply_replica_event;
use molten_raft_runtime::molten_raft_core::transition::begin_rebuild;
use molten_raft_runtime::multiraft::verify_learner_snapshot_bundle;
use tempfile::TempDir;

use super::support::*;

fn step_heartbeat(
    hosts: &mut BTreeMap<String, MultiRaftNodeHost>,
    group_id: MultiRaftGroupId,
    leader: &str,
) -> TestResult<()> {
    let hb = hosts
        .get_mut(leader)
        .ok_or("missing leader")?
        .step_group(group_id, ReplicaEvent::HeartbeatTimeout)
        .map_err(|e| e.to_string())?;
    deliver_all(hosts, hb.outbound_frames)
}

#[test]
fn dynamic_3_4_5_4_3_reconfig_restart_stale_term_and_negative_controls() -> TestResult<()> {
    let group_id = MultiRaftGroupId::ControlPlane;
    let auth = auth_for(group_id);
    let mut hosts = build_dynamic_cluster(group_id, &[NODE_A, NODE_B, NODE_C])?;

    // Planted negative 1: premature reconfig before current-term commit barrier MUST deny with the
    // exact current-term commit barrier error (not an election or auth error).
    elect_leader(&mut hosts, group_id, NODE_A, false)?;
    let premature = hosts.get_mut(NODE_A).ok_or("missing A")?.propose_reconfig(
        group_id,
        labeled_ref("req", "premature"),
        ConfigChange::AddLearner(NODE_D.to_owned()),
        &auth,
    );
    let is_premature_denied = matches!(
        premature,
        Err(MultiRaftRuntimeError::Router(MultiRaftError::Replica(ReplicaError::Denied(
            "dynamic Raft leader must commit an entry in its current term before proposing a membership change"
        ))))
    );
    assert!(is_premature_denied, "expected current-term commit barrier denial, got {premature:?}");

    // Planted negative 2: unauthorized wrong-group capability MUST deny.
    let bad_auth = ReconfigAuthorization {
        actor_id: "rogue-op".to_owned(),
        capability_ref: labeled_ref("reconfig-cap", "wrong"),
        authorized_group_id: MultiRaftGroupId::Vault,
    };
    let unauth = hosts.get_mut(NODE_A).ok_or("missing A")?.propose_reconfig(
        group_id,
        labeled_ref("req", "unauth"),
        ConfigChange::AddLearner(NODE_D.to_owned()),
        &bad_auth,
    );
    let is_unauth_denied = matches!(unauth, Err(MultiRaftRuntimeError::UnauthorizedReconfig { .. }));
    assert!(is_unauth_denied, "expected UnauthorizedReconfig, got {unauth:?}");

    // Commit current-term no-op + workload command.
    step_heartbeat(&mut hosts, group_id, NODE_A)?;
    let cmd = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .propose_command(group_id, labeled_ref("req", "cmd-1"), b"payload-c3".to_vec())
        .map_err(|e| e.to_string())?;
    deliver_all(&mut hosts, cmd.outbound_frames)?;
    step_heartbeat(&mut hosts, group_id, NODE_A)?;

    // Planted negative 3: zero-term AppendEntries errors fail-closed with the exact term-zero
    // denial, and after advancing to term >= 2 via TransferLeadership, stale nonzero term=1
    // AppendEntries receives AppendResponse { success: false, term: current_term }
    // without mutating log or term.
    let zero_term_state = hosts.get(NODE_A).and_then(|h| h.group_state(group_id)).ok_or("missing A state")?;
    let zero_frame = ScopedWireFrame {
        routing_key: MultiRaftRoutingKey::new(group_id, RaftEngineProfile::Dynamic, 1).map_err(|e| e.to_string())?,
        envelope: ReplicaMessageEnvelope {
            group_binding_ref: zero_term_state.profile.group_binding_ref.clone(),
            service_generation: 1,
            from: NODE_B.to_owned(),
            to: NODE_A.to_owned(),
            message: Message::AppendEntries {
                term: 0,
                leader_id: NODE_B.to_owned(),
                prev_log_index: 0,
                prev_log_term: 0,
                entries: Vec::new(),
                leader_commit: 0,
                config_epoch: 1,
                fencing_epoch: 1,
            },
        },
        command_payloads: BTreeMap::new(),
        config_entries: Vec::new(),
        snapshot_config: None,
        snapshot_bytes: None,
    };
    let zero_term_res = hosts.get_mut(NODE_A).ok_or("missing A")?.deliver_scoped_frame(zero_frame);
    let is_zero_term_denied = matches!(
        zero_term_res,
        Err(MultiRaftRuntimeError::Router(MultiRaftError::Replica(ReplicaError::Denied(
            "Raft protocol message cannot use term zero"
        ))))
    );
    assert!(is_zero_term_denied, "expected term-zero denial, got {zero_term_res:?}");

    // Transfer leadership NODE_A -> NODE_B -> NODE_A via Raft §3.10 TimeoutNow so current_term >= 2.
    let xfer_ab = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .step_group(group_id, ReplicaEvent::TransferLeadership {
            target_id: NODE_B.to_owned(),
        })
        .map_err(|e| e.to_string())?;
    deliver_all(&mut hosts, xfer_ab.outbound_frames)?;
    step_heartbeat(&mut hosts, group_id, NODE_B)?;
    let xfer_ba = hosts
        .get_mut(NODE_B)
        .ok_or("missing B")?
        .step_group(group_id, ReplicaEvent::TransferLeadership {
            target_id: NODE_A.to_owned(),
        })
        .map_err(|e| e.to_string())?;
    deliver_all(&mut hosts, xfer_ba.outbound_frames)?;
    step_heartbeat(&mut hosts, group_id, NODE_A)?;
    let current_state = hosts.get(NODE_A).and_then(|h| h.group_state(group_id)).ok_or("missing A state")?;
    let term_before = current_state.current_term;
    assert!(term_before >= 2, "expected term >= 2 after leadership transfer, got {term_before}");
    let log_len_before = current_state.log.len();
    let stale_frame = ScopedWireFrame {
        routing_key: MultiRaftRoutingKey::new(group_id, RaftEngineProfile::Dynamic, 1).map_err(|e| e.to_string())?,
        envelope: ReplicaMessageEnvelope {
            group_binding_ref: current_state.profile.group_binding_ref.clone(),
            service_generation: 1,
            from: NODE_B.to_owned(),
            to: NODE_A.to_owned(),
            message: Message::AppendEntries {
                term: 1,
                leader_id: NODE_B.to_owned(),
                prev_log_index: 0,
                prev_log_term: 0,
                entries: Vec::new(),
                leader_commit: 0,
                config_epoch: 1,
                fencing_epoch: 1,
            },
        },
        command_payloads: BTreeMap::new(),
        config_entries: Vec::new(),
        snapshot_config: None,
        snapshot_bytes: None,
    };
    let stale_reply = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .deliver_scoped_frame(stale_frame)
        .map_err(|e| e.to_string())?;
    let is_rejected_stale = stale_reply.outbound_frames.iter().any(
        |f| matches!(f.envelope.message, Message::AppendResponse { success: false, term, .. } if term == term_before),
    );
    assert!(is_rejected_stale, "stale-term AppendEntries must receive success=false at current term");
    let after_stale = hosts.get(NODE_A).and_then(|h| h.group_state(group_id)).ok_or("missing A state")?;
    assert_eq!(after_stale.log.len(), log_len_before);
    assert_eq!(after_stale.current_term, term_before);

    // 3 -> 4: AddLearner(D), verify overlapping proposal denies, verify early promote denies, snapshot
    // catch-up, PromoteVoter(D).
    let (r_add_d, step_add_d) = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .propose_reconfig(group_id, labeled_ref("req", "add-d"), ConfigChange::AddLearner(NODE_D.to_owned()), &auth)
        .map_err(|e| e.to_string())?;
    let overlap = hosts.get_mut(NODE_A).ok_or("missing A")?.propose_reconfig(
        group_id,
        labeled_ref("req", "overlap-e"),
        ConfigChange::AddLearner(NODE_E.to_owned()),
        &auth,
    );
    let is_overlap_denied = matches!(
        overlap,
        Err(MultiRaftRuntimeError::Router(MultiRaftError::Replica(ReplicaError::Denied(
            "dynamic Raft allows at most one uncommitted configuration change in flight"
        ))))
    );
    assert!(is_overlap_denied, "expected overlapping uncommitted config denial, got {overlap:?}");
    deliver_all(&mut hosts, step_add_d.outbound_frames)?;
    step_heartbeat(&mut hosts, group_id, NODE_A)?;

    let early_promote = hosts.get_mut(NODE_A).ok_or("missing A")?.propose_reconfig(
        group_id,
        labeled_ref("req", "early-prom-d"),
        ConfigChange::PromoteVoter(NODE_D.to_owned()),
        &auth,
    );
    let is_early_promote_denied = matches!(early_promote, Err(MultiRaftRuntimeError::LearnerNotCaughtUp { .. }));
    assert!(is_early_promote_denied, "expected LearnerNotCaughtUp, got {early_promote:?}");

    let _ = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .create_group_snapshot(group_id, b"snap-c3-v1".to_vec())
        .map_err(|e| e.to_string())?;
    let bundle_d = hosts
        .get(NODE_A)
        .ok_or("missing A")?
        .export_learner_snapshot_bundle(group_id)
        .map_err(|e| e.to_string())?;
    let mut bad_bundle = bundle_d.clone();
    bad_bundle.bytes = b"corrupted-bytes".to_vec();
    assert!(matches!(
        verify_learner_snapshot_bundle(NODE_D, &bad_bundle),
        Err(MultiRaftRuntimeError::LearnerSnapshotDigestMismatch { .. })
    ));

    let dir_d = TempDir::new().map_err(|e| e.to_string())?;
    let mut host_d = MultiRaftNodeHost::new(MultiRaftRedbStore::open(dir_d.path()).map_err(|e| e.to_string())?);
    let _ = host_d
        .register_group(dynamic_config(group_id, NODE_D, &[NODE_A, NODE_B, NODE_C], &[NODE_D])?)
        .map_err(|e| e.to_string())?;
    let leader_state_d = hosts.get(NODE_A).and_then(|h| h.group_state(group_id)).ok_or("missing A")?.clone();
    let (_, install_d) = host_d
        .install_verified_learner_snapshot(group_id, &leader_state_d, &bundle_d)
        .map_err(|e| e.to_string())?;
    hosts.insert(NODE_D.to_owned(), host_d);
    deliver_all(&mut hosts, install_d.outbound_frames)?;
    step_heartbeat(&mut hosts, group_id, NODE_A)?;

    let (r_prom_d, step_prom_d) = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .propose_reconfig(group_id, labeled_ref("req", "prom-d"), ConfigChange::PromoteVoter(NODE_D.to_owned()), &auth)
        .map_err(|e| e.to_string())?;
    deliver_all(&mut hosts, step_prom_d.outbound_frames)?;
    step_heartbeat(&mut hosts, group_id, NODE_A)?;
    assert_eq!(r_prom_d.voters.len(), 4);

    // 4 -> 5: AddLearner(E) -> snapshot catch-up -> PromoteVoter(E).
    let (r_add_e, step_add_e) = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .propose_reconfig(group_id, labeled_ref("req", "add-e"), ConfigChange::AddLearner(NODE_E.to_owned()), &auth)
        .map_err(|e| e.to_string())?;
    deliver_all(&mut hosts, step_add_e.outbound_frames)?;
    step_heartbeat(&mut hosts, group_id, NODE_A)?;
    let _ = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .create_group_snapshot(group_id, b"snap-c3-v2".to_vec())
        .map_err(|e| e.to_string())?;
    let bundle_e = hosts
        .get(NODE_A)
        .ok_or("missing A")?
        .export_learner_snapshot_bundle(group_id)
        .map_err(|e| e.to_string())?;
    let leader_state_e = hosts.get(NODE_A).and_then(|h| h.group_state(group_id)).ok_or("missing A")?.clone();
    let mut host_e = MultiRaftNodeHost::in_memory().map_err(|e| e.to_string())?;
    let _ = host_e
        .register_group(dynamic_config(group_id, NODE_E, &[NODE_A, NODE_B, NODE_C, NODE_D], &[NODE_E])?)
        .map_err(|e| e.to_string())?;
    let (_, install_e) = host_e
        .install_verified_learner_snapshot(group_id, &leader_state_e, &bundle_e)
        .map_err(|e| e.to_string())?;
    hosts.insert(NODE_E.to_owned(), host_e);
    deliver_all(&mut hosts, install_e.outbound_frames)?;
    step_heartbeat(&mut hosts, group_id, NODE_A)?;

    let (r_prom_e, step_prom_e) = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .propose_reconfig(group_id, labeled_ref("req", "prom-e"), ConfigChange::PromoteVoter(NODE_E.to_owned()), &auth)
        .map_err(|e| e.to_string())?;
    deliver_all(&mut hosts, step_prom_e.outbound_frames)?;
    step_heartbeat(&mut hosts, group_id, NODE_A)?;
    assert_eq!(r_prom_e.voters.len(), 5);

    // 5 -> 4 -> 3: RemoveVoter(E), RemoveVoter(D).
    let (r_rem_e, step_rem_e) = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .propose_reconfig(group_id, labeled_ref("req", "rem-e"), ConfigChange::RemoveVoter(NODE_E.to_owned()), &auth)
        .map_err(|e| e.to_string())?;
    deliver_all(&mut hosts, step_rem_e.outbound_frames)?;
    step_heartbeat(&mut hosts, group_id, NODE_A)?;
    assert_eq!(r_rem_e.voters.len(), 4);

    let (r_rem_d, step_rem_d) = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .propose_reconfig(group_id, labeled_ref("req", "rem-d"), ConfigChange::RemoveVoter(NODE_D.to_owned()), &auth)
        .map_err(|e| e.to_string())?;
    deliver_all(&mut hosts, step_rem_d.outbound_frames)?;
    step_heartbeat(&mut hosts, group_id, NODE_A)?;
    assert_eq!(r_rem_d.voters.len(), 3);

    let distinct_refs: BTreeSet<&str> = [
        r_add_d.config_ref.as_str(),
        r_prom_d.config_ref.as_str(),
        r_add_e.config_ref.as_str(),
        r_prom_e.config_ref.as_str(),
        r_rem_e.config_ref.as_str(),
        r_rem_d.config_ref.as_str(),
    ]
    .into_iter()
    .collect();
    assert_eq!(distinct_refs.len(), 6);

    // Durable Redb restart snapshot+suffix reconstruction on node-d.
    let expected_d_epoch =
        hosts.get(NODE_D).and_then(|h| h.group_state(group_id)).ok_or("missing D")?.membership.config_epoch;
    let _ = hosts.remove(NODE_D);
    let mut recovered_d = MultiRaftNodeHost::new(MultiRaftRedbStore::open(dir_d.path()).map_err(|e| e.to_string())?);
    let summary_d = recovered_d
        .register_group(dynamic_config(group_id, NODE_D, &[NODE_A, NODE_B, NODE_C], &[NODE_D])?)
        .map_err(|e| e.to_string())?;
    assert_eq!(summary_d.config_epoch, expected_d_epoch);

    // ReadMode::Lease denied on MultiRaftNodeHost.
    let lease_err =
        hosts
            .get_mut(NODE_A)
            .ok_or("missing A")?
            .read_index(group_id, labeled_ref("r", "lease"), ReadMode::Lease);
    let is_lease_denied = matches!(
        lease_err,
        Err(MultiRaftRuntimeError::UnsupportedReadMode {
            mode: ReadMode::Lease,
            ..
        })
    );
    assert!(is_lease_denied, "expected UnsupportedReadMode(Lease), got {lease_err:?}");

    let receipt = C3LiveReceipt {
        schema: RECEIPT_SCHEMA,
        scenario: "dynamic_3_4_5_4_3_reconfig_restart_and_negative_controls",
        initial_state: serde_json::json!({
            "initial_voters": 3,
            "group": "control-plane",
            "driver": "in-process-multiraft-redb",
        }),
        planted_fault: "premature_reconfig + unauthorized_reconfig + zero_term_append + stale_term_append + overlap_reconfig + early_promote + corrupt_snapshot + lease_read",
        observed_outcome: serde_json::json!({
            "distinct_config_refs": distinct_refs.len(),
            "recovered_d_config_epoch": summary_d.config_epoch,
            "premature_barrier_denied": is_premature_denied,
            "unauthorized_denied": is_unauth_denied,
            "zero_term_denied": is_zero_term_denied,
            "stale_term_rejected": is_rejected_stale,
            "overlap_denied": is_overlap_denied,
            "early_promote_denied": is_early_promote_denied,
            "lease_denied": is_lease_denied,
        }),
        pass_predicate: "distinct_config_refs == 6 && recovered_d_config_epoch == expected && all_typed_negatives_denied",
        passed: distinct_refs.len() == 6
            && summary_d.config_epoch == expected_d_epoch
            && is_premature_denied
            && is_unauth_denied
            && is_zero_term_denied
            && is_rejected_stale
            && is_overlap_denied
            && is_early_promote_denied
            && is_lease_denied,
    };
    let _ = record_and_verify_receipt(&receipt)?;
    Ok(())
}

#[test]
fn mixed_profile_denial_and_dynamic_disk_loss_rebuild_proven_vs_unproven_subset() -> TestResult<()> {
    // 1. Mixed static-vs-dynamic profile refusal.
    let mut host = MultiRaftNodeHost::in_memory().map_err(|e| e.to_string())?;
    let _ = host
        .register_group(static_config(
            MultiRaftGroupId::ControlPlane,
            RaftEngineProfile::Static(StaticVoterCount::Three),
            NODE_A,
            &[NODE_A, NODE_B, NODE_C],
        )?)
        .map_err(|e| e.to_string())?;
    let static_reconfig = host.propose_reconfig(
        MultiRaftGroupId::ControlPlane,
        labeled_ref("req", "static-deny"),
        ConfigChange::AddLearner(NODE_D.to_owned()),
        &auth_for(MultiRaftGroupId::ControlPlane),
    );
    let is_static_reconfig_denied = matches!(
        static_reconfig,
        Err(MultiRaftRuntimeError::StaticProfileForbidsDynamicOp {
            group_id: MultiRaftGroupId::ControlPlane,
            profile: RaftEngineProfile::Static(StaticVoterCount::Three),
        })
    );
    assert!(is_static_reconfig_denied, "expected StaticProfileForbidsDynamicOp, got {static_reconfig:?}");

    // 2. Dynamic disk-loss rebuild: unproven subset proof denies fail-closed; proven quorum removal
    //    advances C_auth & fences strictly at max+1.
    let mut dyn_host = MultiRaftNodeHost::in_memory().map_err(|e| e.to_string())?;
    let _ = dyn_host
        .register_group(dynamic_config(MultiRaftGroupId::Dataspace, NODE_D, &[NODE_A, NODE_B, NODE_C, NODE_D], &[])?)
        .map_err(|e| e.to_string())?;
    let base = dyn_host.group_state(MultiRaftGroupId::Dataspace).ok_or("missing dataspace")?.clone();
    let round = labeled_ref("rebuild-round", "d-1");
    let rebuilding = begin_rebuild(&base, RebuildCause::EmptyStart, round.clone(), &MoltenRaftIdentity)
        .map_err(|e| e.to_string())?;
    let report = |from: &str, term: u64| ReplicaMessageEnvelope {
        group_binding_ref: base.profile.group_binding_ref.clone(),
        service_generation: 1,
        from: from.to_owned(),
        to: NODE_D.to_owned(),
        message: Message::RecoveryReport {
            term,
            peer_id: from.to_owned(),
            round_ref: round.clone(),
            observation_ref: labeled_ref("obs", &format!("{from}-{term}")),
            from_index: u64::MAX,
            last_log_index: 10,
            commit_index: 10,
            entries: Vec::new(),
            snapshot: None,
            config_epoch: 2,
            fencing_epoch: 1,
        },
    };
    let s1 = apply_replica_event(
        &rebuilding,
        ReplicaEvent::Message {
            envelope: report(NODE_B, 4),
        },
        &MoltenRaftIdentity,
    )
    .map_err(|e| e.to_string())?;
    let s2 = apply_replica_event(
        &s1.next,
        ReplicaEvent::Message {
            envelope: report(NODE_C, 5),
        },
        &MoltenRaftIdentity,
    )
    .map_err(|e| e.to_string())?;
    assert!(matches!(
        s2.next.rejoin,
        ReplicaRejoin::Rebuilding(Rebuild {
            phase: RebuildPhase::Floor { .. },
            ..
        })
    ));

    let c_auth_3 = MembershipConfig {
        config_epoch: 2,
        config_ref: labeled_ref("cfg", "c-auth-3"),
        voters: BTreeSet::from([NODE_B.to_owned(), NODE_C.to_owned(), NODE_D.to_owned()]),
        witnesses: BTreeSet::new(),
        learners: BTreeSet::new(),
    };
    let removal_entry = ConfigLogEntry {
        log_index: 9,
        term: 4,
        change: ConfigChange::RemoveVoter(NODE_A.to_owned()),
        config: c_auth_3,
    };
    let subset_proof = CommittedRemovalProof::QuorumReports {
        removed_voter: NODE_A.to_owned(),
        removal_entry: Box::new(removal_entry.clone()),
        attestations: vec![
            CommittedRemovalAttestation {
                voter_id: NODE_B.to_owned(),
                commit_index: 10,
                reported_term: 4,
            },
            CommittedRemovalAttestation {
                voter_id: NODE_C.to_owned(),
                commit_index: 10,
                reported_term: 5,
            },
        ],
    };
    let subset_denied = apply_replica_event(
        &s2.next,
        ReplicaEvent::AdvanceRebuildConfig {
            proof: Box::new(subset_proof),
        },
        &MoltenRaftIdentity,
    );
    let is_subset_denied = matches!(
        subset_denied,
        Err(ReplicaError::Denied("cannot advance C_auth past removed voter without proven committed removal"))
    );
    assert!(is_subset_denied, "expected unproven committed removal denial, got {subset_denied:?}");

    let valid_proof = CommittedRemovalProof::QuorumReports {
        removed_voter: NODE_A.to_owned(),
        removal_entry: Box::new(removal_entry),
        attestations: vec![
            CommittedRemovalAttestation {
                voter_id: NODE_A.to_owned(),
                commit_index: 9,
                reported_term: 4,
            },
            CommittedRemovalAttestation {
                voter_id: NODE_B.to_owned(),
                commit_index: 10,
                reported_term: 4,
            },
            CommittedRemovalAttestation {
                voter_id: NODE_C.to_owned(),
                commit_index: 10,
                reported_term: 5,
            },
        ],
    };
    let fenced = apply_replica_event(
        &s2.next,
        ReplicaEvent::AdvanceRebuildConfig {
            proof: Box::new(valid_proof),
        },
        &MoltenRaftIdentity,
    )
    .map_err(|e| e.to_string())?;
    let fence_term = match &fenced.next.rejoin {
        ReplicaRejoin::Rebuilding(r) => r.fence_term().ok_or("expected fenced term")?,
        other => return Err(format!("expected rebuilding fenced state, got {other:?}")),
    };
    assert_eq!(fence_term, 6, "fence_term must equal max(own, reported=5) + 1 = 6");

    let receipt = C3LiveReceipt {
        schema: RECEIPT_SCHEMA,
        scenario: "mixed_profile_denial_and_dynamic_disk_loss_rebuild",
        initial_state: serde_json::json!({"c_auth_voters": 4, "reported_max_term": 5, "driver": "in-process-multiraft-redb"}),
        planted_fault: "static_dynamic_reconfig + unproven_subset_removal_proof",
        observed_outcome: serde_json::json!({
            "static_reconfig_denied": is_static_reconfig_denied,
            "unproven_subset_denied": is_subset_denied,
            "proven_removal_fence_term": fence_term,
        }),
        pass_predicate: "static_reconfig_denied && unproven_subset_denied && proven_removal_fence_term == 6",
        passed: is_static_reconfig_denied && is_subset_denied && fence_term == 6,
    };
    let _ = record_and_verify_receipt(&receipt)?;
    Ok(())
}

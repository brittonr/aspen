//! Dynamic `3 -> 4 -> 5 -> 4 -> 3` single-server reconfiguration, verified learner snapshot
//! catch-up, snapshot+suffix recovery, and negative reconfiguration guards.

use std::collections::BTreeSet;

use molten_raft_core::model::ReadMode;
use molten_raft_core::model::ReplicaEvent;
use molten_raft_core::multiraft::MultiRaftGroupId;
use molten_raft_core::reconfig::ConfigChange;

use super::super::MultiRaftNodeHost;
use super::super::MultiRaftRuntimeError;
use super::super::ReconfigAuthorization;
use super::super::verify_learner_snapshot_bundle;
use super::NODE_A;
use super::NODE_B;
use super::NODE_C;
use super::NODE_D;
use super::NODE_E;
use super::auth_for;
use super::build_dynamic_cluster;
use super::deliver_all;
use super::dynamic_config;
use super::elect_leader;
use crate::identity::labeled_ref;
use crate::store::MultiRaftRedbStore;

// r[verify molten.consensus.dynamic_membership_and_multiraft]
#[test]
fn dynamic_3_to_4_to_5_to_4_to_3_reconfig_with_learner_catchup_and_redb_recovery() -> Result<(), String> {
    let group_id = MultiRaftGroupId::ControlPlane;
    let auth = auth_for(group_id);
    let mut hosts = build_dynamic_cluster(group_id, &[NODE_A, NODE_B, NODE_C])?;
    elect_leader(&mut hosts, group_id, NODE_A, true)?;

    // Commit a workload entry and create a snapshot on leader A so learners catch up via verified
    // snapshot + tail.
    let prop = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .propose_command(group_id, labeled_ref("req", "cmd-1"), b"payload-1".to_vec())
        .map_err(|err| err.to_string())?;
    deliver_all(&mut hosts, prop.outbound_frames)?;
    let hb = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .step_group(group_id, ReplicaEvent::HeartbeatTimeout)
        .map_err(|err| err.to_string())?;
    deliver_all(&mut hosts, hb.outbound_frames)?;

    // Step 1: AddLearner(node-d) -> onboard node-d -> catch up -> PromoteVoter(node-d) (3 -> 4).
    let (r_add_d, step_add_d) = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .propose_reconfig(group_id, labeled_ref("req", "add-d"), ConfigChange::AddLearner(NODE_D.to_owned()), &auth)
        .map_err(|err| err.to_string())?;
    deliver_all(&mut hosts, step_add_d.outbound_frames)?;
    let hb_d = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .step_group(group_id, ReplicaEvent::HeartbeatTimeout)
        .map_err(|err| err.to_string())?;
    deliver_all(&mut hosts, hb_d.outbound_frames)?;

    // Negative check: promoting uncaught-up learner node-d MUST deny fail-closed.
    let early_promote = hosts.get_mut(NODE_A).ok_or("missing A")?.propose_reconfig(
        group_id,
        labeled_ref("req", "early-promote-d"),
        ConfigChange::PromoteVoter(NODE_D.to_owned()),
        &auth,
    );
    assert!(
        matches!(early_promote, Err(MultiRaftRuntimeError::LearnerNotCaughtUp { .. })),
        "expected LearnerNotCaughtUp, got {early_promote:?}"
    );

    // Create a snapshot on leader A and install it onto fresh learner D with digest verification.
    let _snap_step = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .create_group_snapshot(group_id, b"snapshot-state-v1".to_vec())
        .map_err(|err| err.to_string())?;
    let bundle = hosts
        .get(NODE_A)
        .ok_or("missing A")?
        .export_learner_snapshot_bundle(group_id)
        .map_err(|err| err.to_string())?;
    let leader_state_for_d = hosts.get(NODE_A).and_then(|h| h.group_state(group_id)).ok_or("missing A state")?.clone();

    // Planted negative: corrupted snapshot bytes MUST deny digest verification fail-closed.
    let mut corrupted = bundle.clone();
    corrupted.bytes = b"tampered-snapshot".to_vec();
    assert!(matches!(
        verify_learner_snapshot_bundle(NODE_D, &corrupted),
        Err(MultiRaftRuntimeError::LearnerSnapshotDigestMismatch { .. })
    ));

    // Onboard learner D on durable Redb and install verified snapshot + catch-up heartbeat.
    let dir_d = tempfile::tempdir().map_err(|err| err.to_string())?;
    let store_d = MultiRaftRedbStore::open(dir_d.path()).map_err(|err| err.to_string())?;
    let mut host_d = MultiRaftNodeHost::new(store_d);
    let _ = host_d
        .register_group(dynamic_config(group_id, NODE_D, &[NODE_A, NODE_B, NODE_C], &[NODE_D])?)
        .map_err(|err| err.to_string())?;
    let (catchup_receipt, install_report) = host_d
        .install_verified_learner_snapshot(group_id, &leader_state_for_d, &bundle)
        .map_err(|err| err.to_string())?;
    assert_eq!(catchup_receipt.learner_id, NODE_D);
    hosts.insert(NODE_D.to_owned(), host_d);
    deliver_all(&mut hosts, install_report.outbound_frames)?;
    let catchup_hb = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .step_group(group_id, ReplicaEvent::HeartbeatTimeout)
        .map_err(|err| err.to_string())?;
    deliver_all(&mut hosts, catchup_hb.outbound_frames)?;

    // Promote node-d: 3 -> 4 voters.
    let (r_prom_d, step_prom_d) = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .propose_reconfig(group_id, labeled_ref("req", "prom-d"), ConfigChange::PromoteVoter(NODE_D.to_owned()), &auth)
        .map_err(|err| err.to_string())?;
    deliver_all(&mut hosts, step_prom_d.outbound_frames)?;
    let hb_4 = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .step_group(group_id, ReplicaEvent::HeartbeatTimeout)
        .map_err(|err| err.to_string())?;
    deliver_all(&mut hosts, hb_4.outbound_frames)?;
    assert_eq!(r_prom_d.voters.len(), 4);

    // Step 2: AddLearner(node-e) -> catch up -> PromoteVoter(node-e) (4 -> 5 voters).
    let (r_add_e, step_add_e) = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .propose_reconfig(group_id, labeled_ref("req", "add-e"), ConfigChange::AddLearner(NODE_E.to_owned()), &auth)
        .map_err(|err| err.to_string())?;
    deliver_all(&mut hosts, step_add_e.outbound_frames)?;
    let hb_e = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .step_group(group_id, ReplicaEvent::HeartbeatTimeout)
        .map_err(|err| err.to_string())?;
    deliver_all(&mut hosts, hb_e.outbound_frames)?;

    // Capture a fresh snapshot covering AddLearner(node-e) and onboard learner E via verified
    // snapshot + log-tail catch-up.
    let _snap_e = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .create_group_snapshot(group_id, b"snapshot-state-v2".to_vec())
        .map_err(|err| err.to_string())?;
    let bundle_e = hosts
        .get(NODE_A)
        .ok_or("missing A")?
        .export_learner_snapshot_bundle(group_id)
        .map_err(|err| err.to_string())?;
    let leader_state_for_e = hosts.get(NODE_A).and_then(|h| h.group_state(group_id)).ok_or("missing A state")?.clone();

    let mut host_e = MultiRaftNodeHost::in_memory().map_err(|err| err.to_string())?;
    let _ = host_e
        .register_group(dynamic_config(group_id, NODE_E, &[NODE_A, NODE_B, NODE_C, NODE_D], &[NODE_E])?)
        .map_err(|err| err.to_string())?;
    let (catchup_e_receipt, install_e_report) = host_e
        .install_verified_learner_snapshot(group_id, &leader_state_for_e, &bundle_e)
        .map_err(|err| err.to_string())?;
    assert_eq!(catchup_e_receipt.learner_id, NODE_E);
    hosts.insert(NODE_E.to_owned(), host_e);
    deliver_all(&mut hosts, install_e_report.outbound_frames)?;
    let catchup_e = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .step_group(group_id, ReplicaEvent::HeartbeatTimeout)
        .map_err(|err| err.to_string())?;
    deliver_all(&mut hosts, catchup_e.outbound_frames)?;

    let (r_prom_e, step_prom_e) = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .propose_reconfig(group_id, labeled_ref("req", "prom-e"), ConfigChange::PromoteVoter(NODE_E.to_owned()), &auth)
        .map_err(|err| err.to_string())?;
    deliver_all(&mut hosts, step_prom_e.outbound_frames)?;
    let hb_5 = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .step_group(group_id, ReplicaEvent::HeartbeatTimeout)
        .map_err(|err| err.to_string())?;
    deliver_all(&mut hosts, hb_5.outbound_frames)?;
    assert_eq!(r_prom_e.voters.len(), 5);

    // Step 3: RemoveVoter(node-e) (5 -> 4 voters).
    let (r_rem_e, step_rem_e) = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .propose_reconfig(group_id, labeled_ref("req", "rem-e"), ConfigChange::RemoveVoter(NODE_E.to_owned()), &auth)
        .map_err(|err| err.to_string())?;
    deliver_all(&mut hosts, step_rem_e.outbound_frames)?;
    let hb_4b = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .step_group(group_id, ReplicaEvent::HeartbeatTimeout)
        .map_err(|err| err.to_string())?;
    deliver_all(&mut hosts, hb_4b.outbound_frames)?;
    assert_eq!(r_rem_e.voters.len(), 4);

    // Step 4: RemoveVoter(node-d) (4 -> 3 voters).
    let (r_rem_d, step_rem_d) = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .propose_reconfig(group_id, labeled_ref("req", "rem-d"), ConfigChange::RemoveVoter(NODE_D.to_owned()), &auth)
        .map_err(|err| err.to_string())?;
    deliver_all(&mut hosts, step_rem_d.outbound_frames)?;
    let hb_3 = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .step_group(group_id, ReplicaEvent::HeartbeatTimeout)
        .map_err(|err| err.to_string())?;
    deliver_all(&mut hosts, hb_3.outbound_frames)?;
    assert_eq!(r_rem_d.voters.len(), 3);

    // Every transition MUST carry a distinct canonical config_ref.
    let refs: BTreeSet<&str> = [
        r_add_d.config_ref.as_str(),
        r_prom_d.config_ref.as_str(),
        r_add_e.config_ref.as_str(),
        r_prom_e.config_ref.as_str(),
        r_rem_e.config_ref.as_str(),
        r_rem_d.config_ref.as_str(),
    ]
    .into_iter()
    .collect();
    assert_eq!(refs.len(), 6, "all 6 single-server transitions must produce distinct config_refs");

    // Verify durable Redb snapshot + retained suffix reconstruction on node-d after restart!
    let expected_d_epoch = hosts
        .get(NODE_D)
        .and_then(|h| h.group_state(group_id))
        .ok_or("missing D state")?
        .membership
        .config_epoch;
    let _ = hosts.remove(NODE_D);
    let reopened_store_d = MultiRaftRedbStore::open(dir_d.path()).map_err(|err| err.to_string())?;
    let mut recovered_d = MultiRaftNodeHost::new(reopened_store_d);
    let summary_d = recovered_d
        .register_group(dynamic_config(group_id, NODE_D, &[NODE_A, NODE_B, NODE_C], &[NODE_D])?)
        .map_err(|err| err.to_string())?;
    assert_eq!(summary_d.config_epoch, expected_d_epoch);
    assert!(summary_d.config_epoch >= 5, "snapshot+suffix recovery must preserve suffix config entries");

    // ReadMode::Lease MUST deny fail-closed on MultiRaftNodeHost as well.
    let lease_err = hosts.get_mut(NODE_A).ok_or("missing A")?.read_index(
        group_id,
        labeled_ref("read", "lease-deny"),
        ReadMode::Lease,
    );
    assert!(matches!(
        lease_err,
        Err(MultiRaftRuntimeError::UnsupportedReadMode {
            mode: ReadMode::Lease,
            ..
        })
    ));
    Ok(())
}

// r[verify molten.consensus.dynamic_membership_and_multiraft]
#[test]
fn premature_overlapping_and_unauthorized_reconfigs_deny_fail_closed() -> Result<(), String> {
    let group_id = MultiRaftGroupId::Vault;
    let auth = auth_for(group_id);
    let mut hosts = build_dynamic_cluster(group_id, &[NODE_A, NODE_B, NODE_C])?;

    // Elect A WITHOUT committing its election no-op -> current-term commit barrier MUST deny.
    elect_leader(&mut hosts, group_id, NODE_A, false)?;
    let premature = hosts.get_mut(NODE_A).ok_or("missing A")?.propose_reconfig(
        group_id,
        labeled_ref("req", "premature"),
        ConfigChange::AddLearner(NODE_D.to_owned()),
        &auth,
    );
    assert!(premature.is_err(), "reconfig before current-term commit must deny");

    // Unauthorized actor / wrong-group capability MUST deny fail-closed.
    let wrong_group_auth = ReconfigAuthorization {
        actor_id: "operator-alpha".to_owned(),
        capability_ref: labeled_ref("reconfig-cap", "wrong"),
        authorized_group_id: MultiRaftGroupId::ControlPlane,
    };
    let unauth = hosts.get_mut(NODE_A).ok_or("missing A")?.propose_reconfig(
        group_id,
        labeled_ref("req", "unauth"),
        ConfigChange::AddLearner(NODE_D.to_owned()),
        &wrong_group_auth,
    );
    assert!(matches!(unauth, Err(MultiRaftRuntimeError::UnauthorizedReconfig { .. })));

    // Commit current-term no-op, propose one config change, then verify overlapping proposal denies.
    let hb = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .step_group(group_id, ReplicaEvent::HeartbeatTimeout)
        .map_err(|err| err.to_string())?;
    deliver_all(&mut hosts, hb.outbound_frames)?;
    let _first = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .propose_reconfig(group_id, labeled_ref("req", "first-add"), ConfigChange::AddLearner(NODE_D.to_owned()), &auth)
        .map_err(|err| err.to_string())?;
    let overlap = hosts.get_mut(NODE_A).ok_or("missing A")?.propose_reconfig(
        group_id,
        labeled_ref("req", "overlap-add"),
        ConfigChange::AddLearner(NODE_E.to_owned()),
        &auth,
    );
    assert!(overlap.is_err(), "overlapping uncommitted config change must deny");
    Ok(())
}

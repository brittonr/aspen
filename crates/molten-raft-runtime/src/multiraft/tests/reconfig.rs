//! Dynamic `3 -> 4 -> 5 -> 4 -> 3` single-server reconfiguration, verified learner snapshot
//! catch-up, and snapshot+suffix recovery tests.

struct LearnerOnboardSpec<'a> {
    group_id: molten_raft_core::multiraft::ConsensusGroupId,
    learner_id: &'a str,
    voters: &'a [&'a str],
    snapshot_bytes: &'a [u8],
    check_tamper: bool,
}

fn send_leader_heartbeat(
    hosts: &mut std::collections::BTreeMap<String, super::super::GroupClusterManager>,
    group_id: molten_raft_core::multiraft::ConsensusGroupId,
) -> Result<(), String> {
    let hb = hosts
        .get_mut(super::NODE_A)
        .ok_or("missing A")?
        .step_group(group_id, molten_raft_core::model::ReplicaEvent::HeartbeatTimeout)
        .map_err(|err| err.to_string())?;
    super::deliver_all(hosts, hb.outbound_frames)
}

fn commit_reconfig(
    hosts: &mut std::collections::BTreeMap<String, super::super::GroupClusterManager>,
    group_id: molten_raft_core::multiraft::ConsensusGroupId,
    req_label: &str,
    change: molten_raft_core::reconfig::ConfigChange,
) -> Result<super::super::GroupReconfigReceipt, String> {
    let auth = super::auth_for(group_id);
    let (receipt, step) = hosts
        .get_mut(super::NODE_A)
        .ok_or("missing A")?
        .propose_reconfig(
            group_id,
            crate::naming::labeled_ref(crate::naming::RefDomain("req"), req_label),
            change,
            &auth,
        )
        .map_err(|err| err.to_string())?;
    super::deliver_all(hosts, step.outbound_frames)?;
    send_leader_heartbeat(hosts, group_id)?;
    Ok(receipt)
}

fn onboard_learner_with_snapshot(
    hosts: &mut std::collections::BTreeMap<String, super::super::GroupClusterManager>,
    spec: &LearnerOnboardSpec<'_>,
    mut learner_host: super::super::GroupClusterManager,
) -> Result<(), String> {
    let _snap_step = hosts
        .get_mut(super::NODE_A)
        .ok_or("missing A")?
        .create_group_snapshot(spec.group_id, spec.snapshot_bytes.to_vec())
        .map_err(|err| err.to_string())?;
    let bundle = hosts
        .get(super::NODE_A)
        .ok_or("missing A")?
        .export_learner_snapshot_bundle(spec.group_id)
        .map_err(|err| err.to_string())?;
    let leader_state = hosts
        .get(super::NODE_A)
        .and_then(|h| h.group_state(spec.group_id))
        .ok_or("missing A state")?
        .clone();

    if spec.check_tamper {
        let mut corrupted = bundle.clone();
        corrupted.bytes = b"tampered-snapshot".to_vec();
        assert!(matches!(
            super::super::verify_learner_snapshot_bundle(spec.learner_id, &corrupted),
            Err(super::super::GroupHostError::LearnerSnapshotDigestMismatch { .. })
        ));
    }

    let _ = learner_host
        .register_group(super::dynamic_config(spec.group_id, spec.learner_id, spec.voters, &[spec.learner_id])?)
        .map_err(|err| err.to_string())?;
    let (receipt, install_report) = learner_host
        .install_verified_learner_snapshot(spec.group_id, &leader_state, &bundle)
        .map_err(|err| err.to_string())?;
    assert_eq!(receipt.learner_id, spec.learner_id);
    hosts.insert(spec.learner_id.to_owned(), learner_host);
    super::deliver_all(hosts, install_report.outbound_frames)?;
    send_leader_heartbeat(hosts, spec.group_id)
}

fn scale_up_node_d(
    hosts: &mut std::collections::BTreeMap<String, super::super::GroupClusterManager>,
    group_id: molten_raft_core::multiraft::ConsensusGroupId,
    dir_d: &tempfile::TempDir,
) -> Result<(String, String), String> {
    let auth = super::auth_for(group_id);
    let r_add_d = commit_reconfig(
        hosts,
        group_id,
        "add-d",
        molten_raft_core::reconfig::ConfigChange::AddLearner(super::NODE_D.to_owned()),
    )?;
    let early_promote = hosts.get_mut(super::NODE_A).ok_or("missing A")?.propose_reconfig(
        group_id,
        crate::naming::labeled_ref(crate::naming::RefDomain("req"), "early-promote-d"),
        molten_raft_core::reconfig::ConfigChange::PromoteVoter(super::NODE_D.to_owned()),
        &auth,
    );
    assert!(
        matches!(early_promote, Err(super::super::GroupHostError::LearnerNotCaughtUp { .. })),
        "expected LearnerNotCaughtUp, got {early_promote:?}"
    );
    let store_d = crate::storage::GroupRedbStore::open(dir_d.path()).map_err(|err| err.to_string())?;
    onboard_learner_with_snapshot(
        hosts,
        &LearnerOnboardSpec {
            group_id,
            learner_id: super::NODE_D,
            voters: &[super::NODE_A, super::NODE_B, super::NODE_C],
            snapshot_bytes: b"snapshot-state-v1",
            check_tamper: true,
        },
        super::super::GroupClusterManager::new(store_d),
    )?;
    let r_prom_d = commit_reconfig(
        hosts,
        group_id,
        "prom-d",
        molten_raft_core::reconfig::ConfigChange::PromoteVoter(super::NODE_D.to_owned()),
    )?;
    assert_eq!(r_prom_d.voters.len(), 4);
    Ok((r_add_d.config_ref, r_prom_d.config_ref))
}

fn scale_up_node_e(
    hosts: &mut std::collections::BTreeMap<String, super::super::GroupClusterManager>,
    group_id: molten_raft_core::multiraft::ConsensusGroupId,
) -> Result<(String, String), String> {
    let r_add_e = commit_reconfig(
        hosts,
        group_id,
        "add-e",
        molten_raft_core::reconfig::ConfigChange::AddLearner(super::NODE_E.to_owned()),
    )?;
    let host_e = super::super::GroupClusterManager::in_memory().map_err(|err| err.to_string())?;
    onboard_learner_with_snapshot(
        hosts,
        &LearnerOnboardSpec {
            group_id,
            learner_id: super::NODE_E,
            voters: &[super::NODE_A, super::NODE_B, super::NODE_C, super::NODE_D],
            snapshot_bytes: b"snapshot-state-v2",
            check_tamper: false,
        },
        host_e,
    )?;
    let r_prom_e = commit_reconfig(
        hosts,
        group_id,
        "prom-e",
        molten_raft_core::reconfig::ConfigChange::PromoteVoter(super::NODE_E.to_owned()),
    )?;
    assert_eq!(r_prom_e.voters.len(), 5);
    assert!(r_prom_e.voters.contains(super::NODE_E));
    Ok((r_add_e.config_ref, r_prom_e.config_ref))
}

fn verify_node_d_redb_recovery_and_lease_denial(
    hosts: &mut std::collections::BTreeMap<String, super::super::GroupClusterManager>,
    group_id: molten_raft_core::multiraft::ConsensusGroupId,
    dir_d: &tempfile::TempDir,
) -> Result<(), String> {
    let expected_d_epoch = hosts
        .get(super::NODE_D)
        .and_then(|h| h.group_state(group_id))
        .ok_or("missing D state")?
        .membership
        .config_epoch;
    let _ = hosts.remove(super::NODE_D);
    let reopened_store_d = crate::storage::GroupRedbStore::open(dir_d.path()).map_err(|err| err.to_string())?;
    let mut recovered_d = super::super::GroupClusterManager::new(reopened_store_d);
    let summary_d = recovered_d
        .register_group(super::dynamic_config(
            group_id,
            super::NODE_D,
            &[super::NODE_A, super::NODE_B, super::NODE_C],
            &[super::NODE_D],
        )?)
        .map_err(|err| err.to_string())?;
    assert_eq!(summary_d.config_epoch, expected_d_epoch);
    assert!(summary_d.config_epoch >= 5, "snapshot+suffix recovery must preserve suffix config entries");

    let lease_err = hosts.get_mut(super::NODE_A).ok_or("missing A")?.read_index(
        group_id,
        crate::naming::labeled_ref(crate::naming::RefDomain("read"), "lease-deny"),
        molten_raft_core::model::ReadMode::Lease,
    );
    assert!(matches!(
        lease_err,
        Err(super::super::GroupHostError::UnsupportedReadMode {
            mode: molten_raft_core::model::ReadMode::Lease,
            ..
        })
    ));
    Ok(())
}

// r[verify molten.consensus.dynamic_membership_and_multiraft]
#[test]
fn dynamic_3_to_4_to_5_to_4_to_3_reconfig_with_learner_catchup_and_redb_recovery() -> Result<(), String> {
    let group_id = molten_raft_core::multiraft::ConsensusGroupId::ControlPlane;
    let mut hosts = super::build_dynamic_cluster(group_id, &[super::NODE_A, super::NODE_B, super::NODE_C])?;
    super::elect_leader(&mut hosts, group_id, super::NODE_A, true)?;

    let prop = hosts
        .get_mut(super::NODE_A)
        .ok_or("missing A")?
        .propose_command(
            group_id,
            crate::naming::labeled_ref(crate::naming::RefDomain("req"), "cmd-1"),
            b"payload-1".to_vec(),
        )
        .map_err(|err| err.to_string())?;
    super::deliver_all(&mut hosts, prop.outbound_frames)?;
    send_leader_heartbeat(&mut hosts, group_id)?;

    let dir_d = tempfile::tempdir().map_err(|err| err.to_string())?;
    let (ref_add_d, ref_prom_d) = scale_up_node_d(&mut hosts, group_id, &dir_d)?;
    let (ref_add_e, ref_prom_e) = scale_up_node_e(&mut hosts, group_id)?;

    let r_rem_e = commit_reconfig(
        &mut hosts,
        group_id,
        "rem-e",
        molten_raft_core::reconfig::ConfigChange::RemoveVoter(super::NODE_E.to_owned()),
    )?;
    assert_eq!(r_rem_e.voters.len(), 4);
    let r_rem_d = commit_reconfig(
        &mut hosts,
        group_id,
        "rem-d",
        molten_raft_core::reconfig::ConfigChange::RemoveVoter(super::NODE_D.to_owned()),
    )?;
    assert_eq!(r_rem_d.voters.len(), 3);

    let refs: std::collections::BTreeSet<&str> = [
        ref_add_d.as_str(),
        ref_prom_d.as_str(),
        ref_add_e.as_str(),
        ref_prom_e.as_str(),
        r_rem_e.config_ref.as_str(),
        r_rem_d.config_ref.as_str(),
    ]
    .into_iter()
    .collect();
    assert_eq!(refs.len(), 6, "all 6 single-server transitions must produce distinct config_refs");
    verify_node_d_redb_recovery_and_lease_denial(&mut hosts, group_id, &dir_d)
}

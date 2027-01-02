//! Dynamic `live-raft-dynamic-v1` `3 -> 4 -> 5 -> 4 -> 3` reconfiguration, snapshot+suffix
//! durable Redb recovery, stale-term rejection, mixed-profile refusal, and single-member
//! disk-loss rebuild with proven committed removal vs unproven subset denial.

// r[verify molten.consensus.live_raft_static_voter_counts]
// r[verify molten.consensus.dynamic_membership_and_multiraft]

#[path = "../elastic/guards.rs"]
mod guards;
#[path = "../elastic/recovery.rs"]
mod recovery;

use super::support::*;

pub(super) fn step_heartbeat(
    hosts: &mut std::collections::BTreeMap<String, molten_raft_runtime::GroupClusterManager>,
    group_id: molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId,
    leader: &str,
) -> TestResult<()> {
    let hb = hosts
        .get_mut(leader)
        .ok_or("missing leader")?
        .step_group(group_id, molten_raft_runtime::molten_raft_core::model::ReplicaEvent::HeartbeatTimeout)
        .map_err(|e| e.to_string())?;
    deliver_all(hosts, hb.outbound_frames)
}

pub(super) fn commit_reconfig(
    hosts: &mut std::collections::BTreeMap<String, molten_raft_runtime::GroupClusterManager>,
    group_id: molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId,
    req_label: &str,
    change: molten_raft_runtime::molten_raft_core::reconfig::ConfigChange,
) -> TestResult<molten_raft_runtime::GroupReconfigReceipt> {
    let auth = auth_for(group_id);
    let (receipt, step) = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .propose_reconfig(
            group_id,
            molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("req"), req_label),
            change,
            &auth,
        )
        .map_err(|e| e.to_string())?;
    deliver_all(hosts, step.outbound_frames)?;
    step_heartbeat(hosts, group_id, NODE_A)?;
    Ok(receipt)
}

pub(super) struct LearnerOnboard<'a> {
    pub(super) group_id: molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId,
    pub(super) learner_id: &'a str,
    pub(super) voters: &'a [&'a str],
    pub(super) snap_bytes: &'a [u8],
    pub(super) check_tamper: bool,
}

pub(super) fn onboard_learner_with_snapshot(
    hosts: &mut std::collections::BTreeMap<String, molten_raft_runtime::GroupClusterManager>,
    spec: &LearnerOnboard<'_>,
    mut learner_host: molten_raft_runtime::GroupClusterManager,
) -> TestResult<()> {
    let _ = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .create_group_snapshot(spec.group_id, spec.snap_bytes.to_vec())
        .map_err(|e| e.to_string())?;
    let bundle = hosts
        .get(NODE_A)
        .ok_or("missing A")?
        .export_learner_snapshot_bundle(spec.group_id)
        .map_err(|e| e.to_string())?;
    if spec.check_tamper {
        let mut bad_bundle = bundle.clone();
        bad_bundle.bytes = b"corrupted-bytes".to_vec();
        assert!(matches!(
            molten_raft_runtime::multiraft::verify_learner_snapshot_bundle(spec.learner_id, &bad_bundle),
            Err(molten_raft_runtime::GroupHostError::LearnerSnapshotDigestMismatch { .. })
        ));
    }
    let _ = learner_host
        .register_group(dynamic_config(spec.group_id, spec.learner_id, spec.voters, &[spec.learner_id])?)
        .map_err(|e| e.to_string())?;
    let leader_state = hosts.get(NODE_A).and_then(|h| h.group_state(spec.group_id)).ok_or("missing A")?.clone();
    let (receipt, install) = learner_host
        .install_verified_learner_snapshot(spec.group_id, &leader_state, &bundle)
        .map_err(|e| e.to_string())?;
    assert_eq!(receipt.learner_id, spec.learner_id);
    hosts.insert(spec.learner_id.to_owned(), learner_host);
    deliver_all(hosts, install.outbound_frames)?;
    step_heartbeat(hosts, spec.group_id, NODE_A)
}

struct ScaleThreeToFourResult {
    ref_add_d: String,
    ref_prom_d: String,
    is_overlap_denied: bool,
    is_early_promote_denied: bool,
}

fn scale_three_to_four(
    hosts: &mut std::collections::BTreeMap<String, molten_raft_runtime::GroupClusterManager>,
    group_id: molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId,
    dir_d: &tempfile::TempDir,
) -> TestResult<ScaleThreeToFourResult> {
    let auth = auth_for(group_id);
    let (r_add_d, step_add_d) = hosts
        .get_mut(NODE_A)
        .ok_or("missing A")?
        .propose_reconfig(
            group_id,
            molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("req"), "add-d"),
            molten_raft_runtime::molten_raft_core::reconfig::ConfigChange::AddLearner(NODE_D.to_owned()),
            &auth,
        )
        .map_err(|e| e.to_string())?;
    let overlap = hosts.get_mut(NODE_A).ok_or("missing A")?.propose_reconfig(
        group_id,
        molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("req"), "overlap-e"),
        molten_raft_runtime::molten_raft_core::reconfig::ConfigChange::AddLearner(NODE_E.to_owned()),
        &auth,
    );
    let is_overlap_denied = matches!(
        overlap,
        Err(molten_raft_runtime::GroupHostError::Router(
            molten_raft_runtime::molten_raft_core::multiraft::GroupRouterError::Replica(
                molten_raft_runtime::molten_raft_core::denial::ReplicaError::Denied(
                    "dynamic Raft allows at most one uncommitted configuration change in flight"
                )
            )
        ))
    );
    assert!(is_overlap_denied, "expected overlapping uncommitted config denial, got {overlap:?}");
    deliver_all(hosts, step_add_d.outbound_frames)?;
    step_heartbeat(hosts, group_id, NODE_A)?;

    let early_promote = hosts.get_mut(NODE_A).ok_or("missing A")?.propose_reconfig(
        group_id,
        molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("req"), "early-prom-d"),
        molten_raft_runtime::molten_raft_core::reconfig::ConfigChange::PromoteVoter(NODE_D.to_owned()),
        &auth,
    );
    let is_early_promote_denied =
        matches!(early_promote, Err(molten_raft_runtime::GroupHostError::LearnerNotCaughtUp { .. }));
    assert!(is_early_promote_denied, "expected LearnerNotCaughtUp, got {early_promote:?}");

    let host_d = molten_raft_runtime::GroupClusterManager::new(
        molten_raft_runtime::GroupRedbStore::open(dir_d.path()).map_err(|e| e.to_string())?,
    );
    onboard_learner_with_snapshot(
        hosts,
        &LearnerOnboard {
            group_id,
            learner_id: NODE_D,
            voters: &[NODE_A, NODE_B, NODE_C],
            snap_bytes: b"snap-c3-v1",
            check_tamper: true,
        },
        host_d,
    )?;
    let r_prom_d = commit_reconfig(
        hosts,
        group_id,
        "prom-d",
        molten_raft_runtime::molten_raft_core::reconfig::ConfigChange::PromoteVoter(NODE_D.to_owned()),
    )?;
    assert_eq!(r_prom_d.voters.len(), 4);
    Ok(ScaleThreeToFourResult {
        ref_add_d: r_add_d.config_ref,
        ref_prom_d: r_prom_d.config_ref,
        is_overlap_denied,
        is_early_promote_denied,
    })
}

#[test]
fn dynamic_3_4_5_4_3_reconfig_restart_stale_term_and_negative_controls() -> TestResult<()> {
    let group_id = molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId::ControlPlane;
    let auth = auth_for(group_id);
    let mut hosts = build_dynamic_cluster(group_id, &[NODE_A, NODE_B, NODE_C])?;
    let neg = guards::verify_initial_negative_controls(&mut hosts, group_id, &auth)?;

    let dir_d = tempfile::TempDir::new().map_err(|e| e.to_string())?;
    let step_d = scale_three_to_four(&mut hosts, group_id, &dir_d)?;
    let tail_refs = guards::scale_four_to_five_and_down_to_three(&mut hosts, group_id)?;

    let distinct_refs: std::collections::BTreeSet<&str> = [
        step_d.ref_add_d.as_str(),
        step_d.ref_prom_d.as_str(),
        tail_refs[0].as_str(),
        tail_refs[1].as_str(),
        tail_refs[2].as_str(),
        tail_refs[3].as_str(),
    ]
    .into_iter()
    .collect();
    assert_eq!(distinct_refs.len(), 6);
    let (recovered_epoch, expected_d_epoch, is_lease_denied) =
        guards::verify_restart_and_lease_denial(&mut hosts, group_id, &dir_d)?;

    let receipt = C3LiveReceipt {
        schema: RECEIPT_SCHEMA,
        scenario: "dynamic_3_4_5_4_3_reconfig_restart_and_negative_controls",
        initial_state: serde_json::json!({
            "initial_voters": 3, "group": "control-plane", "driver": "in-process-multiraft-redb",
        }),
        planted_fault: "premature_reconfig + unauthorized_reconfig + zero_term_append + stale_term_append + overlap_reconfig + early_promote + corrupt_snapshot + lease_read",
        observed_outcome: serde_json::json!({
            "distinct_config_refs": distinct_refs.len(),
            "recovered_d_config_epoch": recovered_epoch,
            "premature_barrier_denied": neg.is_premature_denied,
            "unauthorized_denied": neg.is_unauth_denied,
            "zero_term_denied": neg.is_zero_term_denied,
            "stale_term_rejected": neg.is_rejected_stale,
            "overlap_denied": step_d.is_overlap_denied,
            "early_promote_denied": step_d.is_early_promote_denied,
            "lease_denied": is_lease_denied,
        }),
        pass_predicate: "distinct_config_refs == 6 && recovered_d_config_epoch == expected && all_typed_negatives_denied",
        passed: distinct_refs.len() == 6
            && recovered_epoch == expected_d_epoch
            && neg.is_premature_denied
            && neg.is_unauth_denied
            && neg.is_zero_term_denied
            && neg.is_rejected_stale
            && step_d.is_overlap_denied
            && step_d.is_early_promote_denied
            && is_lease_denied,
    };
    let _ = record_and_verify_receipt(&receipt)?;
    Ok(())
}

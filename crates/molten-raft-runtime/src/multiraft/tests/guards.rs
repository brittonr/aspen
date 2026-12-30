//! Negative reconfiguration guard tests for premature, unauthorized, and overlapping proposals.

// r[verify molten.consensus.dynamic_membership_and_multiraft]
#[test]
fn premature_overlapping_and_unauthorized_reconfigs_deny_fail_closed() -> Result<(), String> {
    let group_id = molten_raft_core::multiraft::MultiRaftGroupId::Vault;
    let auth = super::auth_for(group_id);
    let mut hosts = super::build_dynamic_cluster(group_id, &[super::NODE_A, super::NODE_B, super::NODE_C])?;

    // Elect A WITHOUT committing its election no-op -> current-term commit barrier MUST deny.
    super::elect_leader(&mut hosts, group_id, super::NODE_A, false)?;
    let premature = hosts.get_mut(super::NODE_A).ok_or("missing A")?.propose_reconfig(
        group_id,
        crate::naming::labeled_ref("req", "premature"),
        molten_raft_core::reconfig::ConfigChange::AddLearner(super::NODE_D.to_owned()),
        &auth,
    );
    assert!(premature.is_err(), "reconfig before current-term commit must deny");

    // Unauthorized actor / wrong-group capability MUST deny fail-closed.
    let wrong_group_auth = super::super::ReconfigAuthorization {
        actor_id: "operator-alpha".to_owned(),
        capability_ref: crate::naming::labeled_ref("reconfig-cap", "wrong"),
        authorized_group_id: molten_raft_core::multiraft::MultiRaftGroupId::ControlPlane,
    };
    let unauth = hosts.get_mut(super::NODE_A).ok_or("missing A")?.propose_reconfig(
        group_id,
        crate::naming::labeled_ref("req", "unauth"),
        molten_raft_core::reconfig::ConfigChange::AddLearner(super::NODE_D.to_owned()),
        &wrong_group_auth,
    );
    assert!(matches!(unauth, Err(super::super::MultiRaftRuntimeError::UnauthorizedReconfig { .. })));

    // Commit current-term no-op, propose one config change, then verify overlapping proposal denies.
    let hb = hosts
        .get_mut(super::NODE_A)
        .ok_or("missing A")?
        .step_group(group_id, molten_raft_core::model::ReplicaEvent::HeartbeatTimeout)
        .map_err(|err| err.to_string())?;
    super::deliver_all(&mut hosts, hb.outbound_frames)?;
    let _first = hosts
        .get_mut(super::NODE_A)
        .ok_or("missing A")?
        .propose_reconfig(
            group_id,
            crate::naming::labeled_ref("req", "first-add"),
            molten_raft_core::reconfig::ConfigChange::AddLearner(super::NODE_D.to_owned()),
            &auth,
        )
        .map_err(|err| err.to_string())?;
    let overlap = hosts.get_mut(super::NODE_A).ok_or("missing A")?.propose_reconfig(
        group_id,
        crate::naming::labeled_ref("req", "overlap-add"),
        molten_raft_core::reconfig::ConfigChange::AddLearner(super::NODE_E.to_owned()),
        &auth,
    );
    assert!(overlap.is_err(), "overlapping uncommitted config change must deny");
    Ok(())
}

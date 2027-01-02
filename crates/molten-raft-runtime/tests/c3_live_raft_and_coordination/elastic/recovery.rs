//! Mixed-profile static-vs-dynamic denial and dynamic single-member disk-loss rebuild proof tests.

use super::super::support::*;

fn verify_static_profile_reconfig_denied() -> TestResult<bool> {
    let mut host = molten_raft_runtime::GroupClusterManager::in_memory().map_err(|e| e.to_string())?;
    let _ = host
        .register_group(static_config(
            molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId::ControlPlane,
            molten_raft_runtime::molten_raft_core::model::EngineProfile::Static(
                molten_raft_runtime::molten_raft_core::model::StaticVoterCount::Three,
            ),
            NODE_A,
            &[NODE_A, NODE_B, NODE_C],
        )?)
        .map_err(|e| e.to_string())?;
    let static_reconfig = host.propose_reconfig(
        molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId::ControlPlane,
        molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("req"), "static-deny"),
        molten_raft_runtime::molten_raft_core::reconfig::ConfigChange::AddLearner(NODE_D.to_owned()),
        &auth_for(molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId::ControlPlane),
    );
    let is_static_reconfig_denied = matches!(
        static_reconfig,
        Err(molten_raft_runtime::GroupHostError::StaticProfileForbidsDynamicOp {
            group_id: molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId::ControlPlane,
            profile: molten_raft_runtime::molten_raft_core::model::EngineProfile::Static(
                molten_raft_runtime::molten_raft_core::model::StaticVoterCount::Three
            ),
        })
    );
    assert!(is_static_reconfig_denied, "expected StaticProfileForbidsDynamicOp, got {static_reconfig:?}");
    assert!(
        host.group_state(molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId::ControlPlane)
            .is_some()
    );
    Ok(is_static_reconfig_denied)
}

fn peer_report_envelope(
    base: &molten_raft_runtime::molten_raft_core::model::ReplicaState,
    round_ref: String,
    from: &str,
    term: u64,
) -> molten_raft_runtime::molten_raft_core::model::ReplicaMessageEnvelope {
    molten_raft_runtime::molten_raft_core::model::ReplicaMessageEnvelope {
        group_binding_ref: base.profile.group_binding_ref.clone(),
        service_generation: 1,
        from: from.to_owned(),
        to: NODE_D.to_owned(),
        message: molten_raft_runtime::molten_raft_core::model::Message::RecoveryReport {
            term,
            peer_id: from.to_owned(),
            round_ref,
            observation_ref: molten_raft_runtime::labeled_ref(
                molten_raft_runtime::RefDomain("obs"),
                &format!("{from}-{term}"),
            ),
            from_index: u64::MAX,
            last_log_index: 10,
            commit_index: 10,
            entries: Vec::new(),
            snapshot: None,
            config_epoch: 2,
            fencing_epoch: 1,
        },
    }
}

fn setup_rebuilding_member_with_two_reports() -> TestResult<molten_raft_runtime::molten_raft_core::model::ReplicaState>
{
    let mut dyn_host = molten_raft_runtime::GroupClusterManager::in_memory().map_err(|e| e.to_string())?;
    let _ = dyn_host
        .register_group(dynamic_config(
            molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId::Dataspace,
            NODE_D,
            &[NODE_A, NODE_B, NODE_C, NODE_D],
            &[],
        )?)
        .map_err(|e| e.to_string())?;
    let base = dyn_host
        .group_state(molten_raft_runtime::molten_raft_core::multiraft::ConsensusGroupId::Dataspace)
        .ok_or("missing dataspace")?
        .clone();
    let round = molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("rebuild-round"), "d-1");
    let rebuilding = molten_raft_runtime::molten_raft_core::transition::begin_rebuild(
        &base,
        molten_raft_runtime::molten_raft_core::model::RebuildCause::EmptyStart,
        round.clone(),
        &molten_raft_runtime::ClusterNodeIdentity,
    )
    .map_err(|e| e.to_string())?;
    let s1 = molten_raft_runtime::molten_raft_core::transition::apply_replica_event(
        &rebuilding,
        molten_raft_runtime::molten_raft_core::model::ReplicaEvent::Message {
            envelope: peer_report_envelope(&base, round.clone(), NODE_B, 4),
        },
        &molten_raft_runtime::ClusterNodeIdentity,
    )
    .map_err(|e| e.to_string())?;
    let s2 = molten_raft_runtime::molten_raft_core::transition::apply_replica_event(
        &s1.next,
        molten_raft_runtime::molten_raft_core::model::ReplicaEvent::Message {
            envelope: peer_report_envelope(&base, round, NODE_C, 5),
        },
        &molten_raft_runtime::ClusterNodeIdentity,
    )
    .map_err(|e| e.to_string())?;
    assert_eq!(s2.next.node_id, NODE_D);
    assert!(matches!(
        s2.next.rejoin,
        molten_raft_runtime::molten_raft_core::model::ReplicaRejoin::Rebuilding(
            molten_raft_runtime::molten_raft_core::model::Rebuild {
                phase: molten_raft_runtime::molten_raft_core::model::RebuildPhase::Floor { .. },
                ..
            }
        )
    ));
    Ok(s2.next)
}

fn build_node_a_removal_entry() -> molten_raft_runtime::molten_raft_core::reconfig::ConfigLogEntry {
    let c_auth_3 = molten_raft_runtime::molten_raft_core::reconfig::MembershipConfig {
        config_epoch: 2,
        config_ref: molten_raft_runtime::labeled_ref(molten_raft_runtime::RefDomain("cfg"), "c-auth-3"),
        voters: std::collections::BTreeSet::from([NODE_B.to_owned(), NODE_C.to_owned(), NODE_D.to_owned()]),
        witnesses: std::collections::BTreeSet::new(),
        learners: std::collections::BTreeSet::new(),
    };
    molten_raft_runtime::molten_raft_core::reconfig::ConfigLogEntry {
        log_index: 9,
        term: 4,
        change: molten_raft_runtime::molten_raft_core::reconfig::ConfigChange::RemoveVoter(NODE_A.to_owned()),
        config: c_auth_3,
    }
}

fn removal_attestation(
    voter_id: &str,
    position: molten_raft_runtime::molten_raft_core::model::LogPosition,
) -> molten_raft_runtime::molten_raft_core::reconfig::CommittedRemovalAttestation {
    molten_raft_runtime::molten_raft_core::reconfig::CommittedRemovalAttestation {
        voter_id: voter_id.to_owned(),
        commit_index: position.index,
        reported_term: position.term,
    }
}

fn verify_removal_proof_fencing(
    rebuilding: &molten_raft_runtime::molten_raft_core::model::ReplicaState,
) -> TestResult<(bool, u64)> {
    let removal_entry = build_node_a_removal_entry();
    let subset_proof = molten_raft_runtime::molten_raft_core::reconfig::CommittedRemovalProof::QuorumReports {
        removed_voter: NODE_A.to_owned(),
        removal_entry: Box::new(removal_entry.clone()),
        attestations: vec![
            removal_attestation(NODE_B, molten_raft_runtime::molten_raft_core::model::LogPosition {
                index: 10,
                term: 4,
            }),
            removal_attestation(NODE_C, molten_raft_runtime::molten_raft_core::model::LogPosition {
                index: 10,
                term: 5,
            }),
        ],
    };
    let subset_denied = molten_raft_runtime::molten_raft_core::transition::apply_replica_event(
        rebuilding,
        molten_raft_runtime::molten_raft_core::model::ReplicaEvent::AdvanceRebuildConfig {
            proof: Box::new(subset_proof),
        },
        &molten_raft_runtime::ClusterNodeIdentity,
    );
    let is_subset_denied = matches!(
        subset_denied,
        Err(molten_raft_runtime::molten_raft_core::denial::ReplicaError::Denied(
            "cannot advance C_auth past removed voter without proven committed removal"
        ))
    );
    assert!(is_subset_denied, "expected unproven committed removal denial, got {subset_denied:?}");

    let valid_proof = molten_raft_runtime::molten_raft_core::reconfig::CommittedRemovalProof::QuorumReports {
        removed_voter: NODE_A.to_owned(),
        removal_entry: Box::new(removal_entry),
        attestations: vec![
            removal_attestation(NODE_A, molten_raft_runtime::molten_raft_core::model::LogPosition {
                index: 9,
                term: 4,
            }),
            removal_attestation(NODE_B, molten_raft_runtime::molten_raft_core::model::LogPosition {
                index: 10,
                term: 4,
            }),
            removal_attestation(NODE_C, molten_raft_runtime::molten_raft_core::model::LogPosition {
                index: 10,
                term: 5,
            }),
        ],
    };
    let fenced = molten_raft_runtime::molten_raft_core::transition::apply_replica_event(
        rebuilding,
        molten_raft_runtime::molten_raft_core::model::ReplicaEvent::AdvanceRebuildConfig {
            proof: Box::new(valid_proof),
        },
        &molten_raft_runtime::ClusterNodeIdentity,
    )
    .map_err(|e| e.to_string())?;
    let fence_term = match &fenced.next.rejoin {
        molten_raft_runtime::molten_raft_core::model::ReplicaRejoin::Rebuilding(r) => {
            r.fence_term().ok_or("expected fenced term")?
        }
        other => return Err(format!("expected rebuilding fenced state, got {other:?}")),
    };
    assert_eq!(fence_term, 6, "fence_term must equal max(own, reported=5) + 1 = 6");
    Ok((is_subset_denied, fence_term))
}

#[test]
fn mixed_profile_denial_and_dynamic_disk_loss_rebuild_proven_vs_unproven_subset() -> TestResult<()> {
    let is_static_reconfig_denied = verify_static_profile_reconfig_denied()?;
    let rebuilding = setup_rebuilding_member_with_two_reports()?;
    let (is_subset_denied, fence_term) = verify_removal_proof_fencing(&rebuilding)?;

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

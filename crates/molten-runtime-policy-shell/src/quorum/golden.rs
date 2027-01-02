//! Byte-parity goldens for the control registry kernel: canonical refs captured from the
//! pre-extraction `IOValue` implementation, folded into one digest per scenario.

#![cfg(test)]

use super::*;

fn g_ref(label: &str) -> String {
    molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::record(
        "raft-control-golden-ref",
        vec![molten_preserves_core::build::string(label)],
    ))
}

fn g_hash(value: &PackedValue) -> String {
    molten_preserves_core::build::canonical_hash(value)
}

fn digest(refs: &[String]) -> String {
    molten_preserves_core::build::content_ref_from_bytes(refs.join("\n").as_bytes())
}

fn envelope(runtime: &ControlRegistryRuntime, session: &str, sequence: u64, command: PackedValue) -> PackedValue {
    raft_command_envelope_value(&RaftCommandEnvelopeInput {
        group_ref: runtime.manifest.manifest_ref.clone(),
        client_session: session.to_string(),
        sequence,
        command,
        authority_refs: vec![g_ref("authority")],
        policy_refs: runtime.manifest.policy_refs.clone(),
        resource_refs: runtime.manifest.resource_refs.clone(),
        evidence_refs: vec![g_ref("evidence")],
    })
    .expect("golden envelope")
}

struct CommandSpec<'a> {
    operation: &'a str,
    namespace: &'a str,
    name: &'a str,
    target: Option<&'a str>,
}

fn command(spec: CommandSpec<'_>) -> PackedValue {
    control_registry_command_value(&ControlRegistryCommandInput {
        operation: spec.operation.to_string(),
        namespace: spec.namespace.to_string(),
        name: spec.name.to_string(),
        target_ref: spec.target.map(g_ref),
    })
    .expect("golden command")
}

fn registry_refs(runtime: &ControlRegistryRuntime, refs: &mut Vec<String>) {
    refs.push(runtime.manifest.manifest_ref.clone());
    refs.push(runtime.state.state_ref.clone());
    refs.extend(runtime.log_entries.iter().map(|entry| entry.entry_ref.clone()));
    refs.extend(runtime.commit_receipts.iter().map(|receipt| receipt.receipt_ref.clone()));
    refs.extend(runtime.registry_receipts.iter().map(|receipt| receipt.receipt_ref.clone()));
    refs.extend(runtime.predicate_receipts.iter().map(|receipt| receipt.predicate_ref.clone()));
}

fn proposal_steps(runtime: &mut ControlRegistryRuntime, refs: &mut Vec<String>) {
    let initial_len = refs.len();
    let set = envelope(
        runtime,
        "client:golden",
        1,
        command(CommandSpec {
            operation: "set-receipt-index",
            namespace: "receipt-index",
            name: "golden",
            target: Some("t1"),
        }),
    );
    let proposals = [
        set.clone(),
        set,
        envelope(
            runtime,
            "client:golden",
            1,
            command(CommandSpec {
                operation: "set-receipt-index",
                namespace: "receipt-index",
                name: "other",
                target: Some("t2"),
            }),
        ),
        envelope(
            runtime,
            "client:golden",
            2,
            command(CommandSpec {
                operation: "remove",
                namespace: "receipt-index",
                name: "golden",
                target: None,
            }),
        ),
        envelope(
            runtime,
            "client:golden",
            3,
            molten_preserves_core::build::record("actor-message", vec![molten_preserves_core::build::string("hello")]),
        ),
        envelope(
            runtime,
            "client:golden",
            4,
            molten_preserves_core::build::record("unknown-command", vec![molten_preserves_core::build::string("x")]),
        ),
    ];
    for value in &proposals {
        let proposal = propose_control_registry_command(runtime, value).expect("golden proposal");
        refs.push(proposal.decision.clone());
        refs.push(proposal.commit_receipt.receipt_ref.clone());
        refs.push(proposal.registry_receipt.receipt_ref.clone());
        refs.extend(proposal.registry_receipt.diagnostics.iter().cloned());
    }
    debug_assert_eq!(proposals.len(), 6);
    debug_assert!(refs.len() > initial_len);
}

fn read_steps(runtime: &ControlRegistryRuntime, refs: &mut Vec<String>) {
    for mode in [
        READ_CONSISTENCY_LOCAL_COMMITTED,
        READ_CONSISTENCY_LOCAL_STALE,
        READ_CONSISTENCY_LINEARIZABLE,
    ] {
        for name in ["harness-gate", "missing"] {
            let read = read_control_registry(&ControlRegistryReadInput {
                runtime,
                read_consistency_mode: mode.to_string(),
                namespace: "receipt-index".to_string(),
                name: name.to_string(),
                authority_refs: vec![g_ref("authority")],
                resource_refs: vec![g_ref("resource")],
            })
            .expect("golden read");
            refs.push(read.receipt_ref.clone());
            refs.push(g_hash(
                &normalized_raft_read_receipt_value(&read, INITIAL_CONSENSUS_ENGINE_EPOCH).expect("normalized read"),
            ));
        }
    }
}

fn snapshot_steps(runtime: &ControlRegistryRuntime, refs: &mut Vec<String>) {
    let initial_len = refs.len();
    let snapshot = snapshot_control_registry(&RaftSnapshotInput {
        group_ref: runtime.manifest.manifest_ref.clone(),
        term: runtime.term,
        index: runtime.committed_index,
        state: runtime.state.value.clone(),
        log_refs: runtime.log_entries.iter().map(|entry| entry.entry_ref.clone()).collect(),
    })
    .expect("golden snapshot");
    refs.push(snapshot.snapshot_ref.clone());
    for (group_ref, entries) in [
        (runtime.manifest.manifest_ref.clone(), Vec::new()),
        (g_ref("other-group"), runtime.log_entries.iter().map(|entry| entry.value.clone()).collect()),
    ] {
        let recovery = recover_control_registry(&RaftRecoveryInput {
            group_ref,
            snapshot: snapshot.value.clone(),
            log_entries: entries,
        })
        .expect("golden recovery");
        refs.push(recovery.receipt_ref);
    }
    for receipt in &runtime.commit_receipts {
        refs.push(g_hash(
            &normalized_raft_commit_receipt_value(receipt, INITIAL_CONSENSUS_ENGINE_EPOCH).expect("normalized"),
        ));
    }
    debug_assert!(!snapshot.snapshot_ref.is_empty());
    debug_assert!(refs.len() > initial_len);
}

fn engine_steps(runtime: &ControlRegistryRuntime, refs: &mut Vec<String>) {
    let initial_len = refs.len();
    let registry = default_consensus_engine_registry().expect("engine registry");
    refs.push(registry.registry_ref.clone());
    refs.extend(registry.entries.iter().map(|entry| entry.descriptor_ref.clone()));
    refs.push(resolve_control_registry_engine(&runtime.manifest).expect("resolve").receipt_ref);
    refs.push(resolve_control_registry_model_engine(&runtime.manifest).expect("resolve model").receipt_ref);
    for (operation, presented, activation) in [
        ("write", 1, None),
        ("write", 2, Some(g_ref("activation"))),
        ("linearizable-read", 2, None),
    ] {
        let gate = consensus_engine_epoch_gate(&ConsensusEngineEpochGateInput {
            operation: operation.to_string(),
            active_profile: CONSENSUS_PROFILE_RAFT.to_string(),
            active_engine_epoch: 2,
            presented_profile: CONSENSUS_PROFILE_RAFT.to_string(),
            presented_engine_epoch: presented,
            activation_receipt_ref: activation,
        })
        .expect("golden gate");
        refs.push(gate.receipt_ref);
    }
    debug_assert!(!registry.registry_ref.is_empty());
    debug_assert!(refs.len() > initial_len);
}

fn placement_steps(refs: &mut Vec<String>) {
    let initial_len = refs.len();
    let members = vec![g_ref("member-a"), g_ref("member-b"), g_ref("member-c")];
    let placement_input = ConsensusPlacementInput {
        group_id: DEFAULT_GROUP_ID.to_string(),
        candidate_members: members.clone(),
        admitted_members: members.clone(),
        fault_domain_refs: vec![g_ref("domain-a"), g_ref("domain-b"), g_ref("domain-c")],
        fault_domain_policy_ref: g_ref("fault-policy"),
        membership_refs: vec![g_ref("membership")],
        placement_policy_refs: vec![g_ref("placement-policy")],
        majority_reachable: true,
        latency_diagnostics: vec!["bounded-fixture-latency".to_string()],
        denied_candidates: Vec::new(),
        refresh_refs: vec![g_ref("refresh")],
    };
    let placement = consensus_placement_report(&placement_input).expect("placement");
    refs.push(placement.report_ref.clone());
    let simulation = run_consensus_simulation(&ConsensusSimulationInput {
        scenario: SCENARIO_MAJORITY_PROGRESS.to_string(),
        algorithm_profile: CONSENSUS_PROFILE_RAFT.to_string(),
        topology_ref: g_ref("topology"),
        membership_refs: members,
        fault_plan_ref: g_ref("fault-plan"),
        operation_ids: vec![g_ref("operation")],
        connected_replicas: 3,
        proposer_ref: Some(g_ref("member-a")),
        required_evidence_refs: vec![g_ref("raft-evidence")],
        placement_ref: Some(placement.report_ref),
        local_state_fresh: true,
        requested_read_consistency: READ_CONSISTENCY_LINEARIZABLE.to_string(),
    })
    .expect("simulation");
    refs.push(simulation.receipt_ref);
    let claim = consensus_claim_boundary_receipt(&ConsensusClaimBoundaryInput {
        group_ref: g_ref("group"),
        claim: "linearizable".to_string(),
        evidence_refs: vec![g_ref("claim-evidence")],
    })
    .expect("claim");
    refs.push(claim.receipt_ref);
    debug_assert_eq!(refs.len(), initial_len.saturating_add(3));
    debug_assert!(refs[initial_len..].iter().all(|item| !item.is_empty()));
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn control_registry_refs_match_the_pre_extraction_encoding() {
    let mut runtime = run_control_registry_fixture().expect("fixture");
    let mut refs = Vec::new();
    registry_refs(&runtime, &mut refs);
    proposal_steps(&mut runtime, &mut refs);
    registry_refs(&runtime, &mut refs);
    read_steps(&runtime, &mut refs);
    snapshot_steps(&runtime, &mut refs);
    engine_steps(&runtime, &mut refs);
    placement_steps(&mut refs);
    let registry_digest = digest(&refs);
    println!("golden control registry: {} {registry_digest} {}", runtime.state.state_ref, refs.len());
    assert_eq!(runtime.state.state_ref, GOLDEN_REGISTRY_STATE_REF);
    assert_eq!(registry_digest, GOLDEN_REGISTRY_DIGEST);
}

// Captured from the pre-extraction `IOValue` implementation (commit 524d3e08a). The digest was
// recaptured when `admit-live-raft-production-cohort` registered the live Raft engine, which adds
// a descriptor ref and changes the registry ref; the state ref is unchanged.
const GOLDEN_REGISTRY_STATE_REF: &str = "blake3:dd153ee3c0203d69d11bcc06e24eb39f24d7c87494f63ac98147ac8b3c14cc5f";
const GOLDEN_REGISTRY_DIGEST: &str = "blake3:e22825d131ebdbd2da780f257cb86f459d81be8aa8a8e977c768abc8ec58d3ac";

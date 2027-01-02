//! The engine registry: admission, runtime selection, conformance, normalized receipts,
//! switchover, and engine-epoch fencing.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::roster::*;

struct AdmissionSpec<'a> {
    algorithm_profile: &'a str,
    profile_version: &'a str,
    environment: &'a str,
}

fn admission(spec: AdmissionSpec<'_>) -> ConsensusEngineAdmissionInput {
    ConsensusEngineAdmissionInput {
        algorithm_profile: spec.algorithm_profile.to_owned(),
        profile_version: spec.profile_version.to_owned(),
        requested_environment: spec.environment.to_owned(),
        requested_read_consistency: crate::vocab::READ_CONSISTENCY_LOCAL_COMMITTED.to_owned(),
        required_capabilities: vec![
            ENGINE_CAPABILITY_PROPOSAL.to_owned(),
            ENGINE_CAPABILITY_LOCAL_COMMITTED_READ.to_owned(),
        ],
    }
}

fn admit_diagnostics(registry: &ConsensusEngineRegistry, input: &ConsensusEngineAdmissionInput) -> String {
    let receipt = admit_consensus_engine(registry, input).expect("admission receipt");
    assert_eq!(receipt.decision, ENGINE_DECISION_DENY);
    receipt.diagnostics.join(";")
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn engine_registry_admission_and_runtime_selection_are_fail_closed() {
    // r[verify molten.consensus.engine_registry]
    // r[verify molten.consensus.engine_admission_policy]
    // r[verify molten.consensus.runtime_engine_selection]
    let registry = default_consensus_engine_registry().expect("engine registry");
    assert_eq!(registry.entries.len(), DEFAULT_CONSENSUS_ENGINE_REGISTRY_LEN);
    assert_eq!(parse_consensus_engine_registry(&registry.value).expect("reparse"), registry);
    let raft = |environment| {
        admission(AdmissionSpec {
            algorithm_profile: CONSENSUS_PROFILE_RAFT,
            profile_version: CONSENSUS_PROFILE_VERSION_RAFT,
            environment,
        })
    };
    let production = admit_diagnostics(&registry, &raft(CONSENSUS_ENVIRONMENT_PRODUCTION));
    assert!(production.contains("not admitted for production runtime"));

    let model_admission = admit_consensus_engine(&registry, &raft(CONSENSUS_ENVIRONMENT_MODEL)).expect("model");
    assert_eq!(model_admission.decision, ENGINE_DECISION_PASS);
    let descriptor = model_admission.descriptor.as_ref().expect("descriptor");
    assert!(consensus_engine_readback_summary(descriptor).contains("model-only-denied-production"));
    let reparsed = parse_consensus_engine_admission_receipt(&model_admission.value).expect("reparse admission");
    assert_eq!(reparsed.receipt_ref, model_admission.receipt_ref);
    let linearizable = ConsensusEngineAdmissionInput {
        requested_read_consistency: crate::vocab::READ_CONSISTENCY_LINEARIZABLE.to_owned(),
        required_capabilities: vec![ENGINE_CAPABILITY_LINEARIZABLE_READ.to_owned()],
        ..raft(CONSENSUS_ENVIRONMENT_MODEL)
    };
    let linearizable = admit_diagnostics(&registry, &linearizable);
    assert!(linearizable.contains("unsupported read consistency mode"));
    assert!(linearizable.contains("unsupported consensus engine capability"));

    let manifest = control_registry_fixture_manifest_value().expect("manifest");
    let runtime = new_control_registry_model_runtime(&manifest).expect("model runtime selected through registry");
    assert!(control_registry_summary(&runtime).contains("engine=in-process-raft-control-registry-v1"));
    let production = new_control_registry_production_runtime(&manifest).expect_err("model profile denied");
    assert!(production.to_string().contains("not admitted for production runtime"));

    let denials = [
        (
            admission(AdmissionSpec {
                algorithm_profile: "unknown-profile",
                profile_version: "unknown-v1",
                environment: CONSENSUS_ENVIRONMENT_PRODUCTION,
            }),
            "unsupported consensus engine profile",
        ),
        (
            admission(AdmissionSpec {
                algorithm_profile: "disabled-fixture-engine",
                profile_version: "disabled-fixture-v1",
                environment: CONSENSUS_ENVIRONMENT_PRODUCTION,
            }),
            "disabled",
        ),
        (
            admission(AdmissionSpec {
                algorithm_profile: CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL,
                profile_version: CONSENSUS_PROFILE_VERSION_LEADERLESS_EXPERIMENTAL,
                environment: CONSENSUS_ENVIRONMENT_PRODUCTION,
            }),
            "not admitted for production",
        ),
        (
            admission(AdmissionSpec {
                algorithm_profile: CONSENSUS_PROFILE_RAFT,
                profile_version: "wrong-version",
                environment: CONSENSUS_ENVIRONMENT_PRODUCTION,
            }),
            "version mismatch",
        ),
    ];
    for (input, expected) in &denials {
        assert!(admit_diagnostics(&registry, input).contains(expected), "{expected}");
    }
}

#[test]
fn consensus_engine_conformance_fixtures_cover_positive_and_negative_paths() {
    // r[verify molten.testing.consensus_engine_conformance]
    // r[verify molten.testing.consensus_registry_negative_fixtures]
    // r[verify molten.testing.consensus_switchover_fixtures]
    let runtime = super::support::fixture_runtime();
    let normalized = normalized_raft_commit_receipt_value(&runtime.commit_receipts[0], INITIAL_CONSENSUS_ENGINE_EPOCH)
        .expect("normalized");
    let pass = consensus_engine_conformance_receipt(&ConsensusEngineConformanceInput {
        algorithm_profile: CONSENSUS_PROFILE_RAFT.to_owned(),
        profile_version: CONSENSUS_PROFILE_VERSION_RAFT.to_owned(),
        fixture_id: "raft-control-registry-fixture".to_owned(),
        passed_cases: required_conformance_cases().iter().map(|value| (*value).to_owned()).collect(),
        expected_state_ref: runtime.state.state_ref.clone(),
        actual_state_ref: runtime.state.state_ref.clone(),
        normalized_receipt_refs: vec![molten_preserves_core::build::canonical_hash(&normalized)],
    })
    .expect("conformance pass");
    assert_eq!(pass.decision, ENGINE_DECISION_PASS);
    assert_eq!(
        parse_consensus_engine_conformance_receipt(&pass.value).expect("reparse").receipt_ref,
        pass.receipt_ref
    );

    let negative = consensus_engine_conformance_receipt(&ConsensusEngineConformanceInput {
        algorithm_profile: CONSENSUS_PROFILE_RAFT.to_owned(),
        profile_version: CONSENSUS_PROFILE_VERSION_RAFT.to_owned(),
        fixture_id: "raft-negative-fixture".to_owned(),
        passed_cases: vec![CONFORMANCE_CASE_PROPOSAL.to_owned()],
        expected_state_ref: runtime.state.state_ref.clone(),
        actual_state_ref: super::support::test_ref("wrong-state"),
        normalized_receipt_refs: Vec::new(),
    })
    .expect("conformance deny");
    assert_eq!(negative.decision, ENGINE_DECISION_DENY);
    assert!(negative.diagnostics.join(";").contains("missing consensus engine conformance case"));
    assert!(negative.diagnostics.join(";").contains("replay state mismatch"));
}

#[test]
fn normalized_receipts_switchover_and_epoch_gates_cover_safe_and_unsafe_paths() {
    // r[verify molten.consensus.engine_interface]
    // r[verify molten.consensus.engine_switchover_receipts]
    // r[verify molten.consensus.engine_switchover_fencing]
    let mut runtime = super::support::fresh_runtime();
    let command = super::support::command_for_receipt_index(super::support::ReceiptIndexCommand {
        name: "normalized",
        target_label: "normalized-target",
    });
    let envelope = super::support::envelope_for(
        &runtime,
        "client:normalized",
        super::support::RAFT_TEST_INITIAL_SEQUENCE,
        command,
    );
    let proposal =
        propose_control_registry_command(&mut runtime, &envelope, &super::support::LabelScreen).expect("proposal");
    let commit_value = normalized_raft_commit_receipt_value(&proposal.commit_receipt, INITIAL_CONSENSUS_ENGINE_EPOCH)
        .expect("normalized commit");
    let normalized_commit = parse_consensus_engine_receipt(&commit_value).expect("parse normalized commit");
    assert_eq!(normalized_commit.decision, ENGINE_DECISION_PASS);
    assert_eq!(normalized_commit.receipt_kind, NORMALIZED_RECEIPT_KIND_COMMIT);

    let read = read_control_registry(&ControlRegistryReadInput {
        runtime: &runtime,
        read_consistency_mode: crate::vocab::READ_CONSISTENCY_LOCAL_COMMITTED.to_owned(),
        namespace: "receipt-index".to_owned(),
        name: "normalized".to_owned(),
        authority_refs: super::support::auth(),
        resource_refs: super::support::resources(),
    })
    .expect("read");
    let read_value =
        normalized_raft_read_receipt_value(&read, INITIAL_CONSENSUS_ENGINE_EPOCH).expect("normalized read");
    let normalized_read = parse_consensus_engine_receipt(&read_value).expect("parse normalized read");
    assert_eq!(normalized_read.receipt_kind, NORMALIZED_RECEIPT_KIND_READ);
    assert_eq!(normalized_read.engine_epoch, INITIAL_CONSENSUS_ENGINE_EPOCH);

    let next_epoch = INITIAL_CONSENSUS_ENGINE_EPOCH.saturating_add(NEXT_CONSENSUS_ENGINE_EPOCH_STEP);
    let switchover_input = ConsensusEngineSwitchoverInput {
        source_profile: CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL.to_owned(),
        source_version: CONSENSUS_PROFILE_VERSION_LEADERLESS_EXPERIMENTAL.to_owned(),
        target_profile: CONSENSUS_PROFILE_RAFT.to_owned(),
        target_version: CONSENSUS_PROFILE_VERSION_RAFT.to_owned(),
        active_engine_epoch: INITIAL_CONSENSUS_ENGINE_EPOCH,
        target_engine_epoch: next_epoch,
        source_state_ref: runtime.state.state_ref.clone(),
        target_bootstrap_state_ref: runtime.state.state_ref.clone(),
        membership_refs: vec![super::support::test_ref("membership")],
        placement_refs: vec![super::support::test_ref("placement")],
        replay_conformance_refs: vec![normalized_commit.receipt_ref.clone()],
        currentness_evidence_refs: vec![normalized_read.receipt_ref.clone()],
        operator_approval_refs: vec![super::support::test_ref("operator-approval")],
        rollback_posture: "rollback-supported".to_owned(),
    };
    let switchover = consensus_engine_model_switchover_receipt(&switchover_input).expect("model switchover");
    assert_eq!(switchover.decision, ENGINE_DECISION_PASS);
    let reparsed = parse_consensus_engine_switchover_receipt(&switchover.value).expect("reparse switchover");
    assert_eq!(reparsed.target_profile, CONSENSUS_PROFILE_RAFT);
    let production_switchover = consensus_engine_switchover_receipt(&switchover_input).expect("production denial");
    assert_eq!(production_switchover.decision, ENGINE_DECISION_DENY);
    assert!(production_switchover.diagnostics.join(";").contains("target engine admission denied"));

    assert_unsafe_switchover_and_stale_epochs_denied(UnsafeSwitchoverSpec {
        state_ref: &runtime.state.state_ref,
        next_epoch,
        activation_receipt_ref: &switchover.receipt_ref,
    });
}

struct UnsafeSwitchoverSpec<'a> {
    state_ref: &'a str,
    next_epoch: u64,
    activation_receipt_ref: &'a str,
}

/// An unsafe switchover is denied, a writer on the old epoch is fenced, and the target engine
/// cannot serve a linearizable read before activation.
fn assert_unsafe_switchover_and_stale_epochs_denied(spec: UnsafeSwitchoverSpec<'_>) {
    let UnsafeSwitchoverSpec {
        state_ref,
        next_epoch,
        activation_receipt_ref,
    } = spec;
    let unsafe_switchover = consensus_engine_switchover_receipt(&ConsensusEngineSwitchoverInput {
        source_profile: CONSENSUS_PROFILE_RAFT.to_owned(),
        source_version: CONSENSUS_PROFILE_VERSION_RAFT.to_owned(),
        target_profile: CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL.to_owned(),
        target_version: CONSENSUS_PROFILE_VERSION_LEADERLESS_EXPERIMENTAL.to_owned(),
        active_engine_epoch: INITIAL_CONSENSUS_ENGINE_EPOCH,
        target_engine_epoch: INITIAL_CONSENSUS_ENGINE_EPOCH,
        source_state_ref: state_ref.to_owned(),
        target_bootstrap_state_ref: state_ref.to_owned(),
        membership_refs: Vec::new(),
        placement_refs: Vec::new(),
        replay_conformance_refs: Vec::new(),
        currentness_evidence_refs: Vec::new(),
        operator_approval_refs: Vec::new(),
        rollback_posture: "unsafe".to_owned(),
    })
    .expect("unsafe switchover");
    assert_eq!(unsafe_switchover.decision, ENGINE_DECISION_DENY);
    assert!(unsafe_switchover.diagnostics.join(";").contains("target engine admission denied"));

    let gate =
        |active_profile: &str, active_epoch, presented_profile: &str, presented_epoch, activation: Option<&str>| {
            consensus_engine_epoch_gate(&ConsensusEngineEpochGateInput {
                operation: "write".to_owned(),
                active_profile: active_profile.to_owned(),
                active_engine_epoch: active_epoch,
                presented_profile: presented_profile.to_owned(),
                presented_engine_epoch: presented_epoch,
                activation_receipt_ref: activation.map(str::to_owned),
            })
            .expect("epoch gate")
        };
    let current = gate(CONSENSUS_PROFILE_RAFT, next_epoch, CONSENSUS_PROFILE_RAFT, next_epoch, None);
    assert_eq!(current.decision, ENGINE_DECISION_PASS);
    let stale_writer = gate(
        CONSENSUS_PROFILE_RAFT,
        next_epoch,
        CONSENSUS_PROFILE_RAFT,
        INITIAL_CONSENSUS_ENGINE_EPOCH,
        Some(activation_receipt_ref),
    );
    assert_eq!(stale_writer.decision, ENGINE_DECISION_DENY);
    assert!(stale_writer.diagnostics.join(";").contains("stale engine epoch"));
    let target_read = gate(
        CONSENSUS_PROFILE_RAFT,
        INITIAL_CONSENSUS_ENGINE_EPOCH,
        CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL,
        next_epoch,
        None,
    );
    assert_eq!(target_read.decision, ENGINE_DECISION_DENY);
    assert!(target_read.diagnostics.join(";").contains("not activated"));
    assert_eq!(parse_consensus_engine_epoch_gate(&current.value).expect("reparse gate"), current);
    let error = parse_consensus_engine_epoch_gate(&target_read.value).expect_err("a denied gate does not parse");
    assert_eq!(error.to_string(), "consensus engine epoch gate missing passing active-engine-epoch-bound check");
}

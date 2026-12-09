use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[test]
fn invariant_evaluation_reports_the_first_exact_failure_boundary() {
    let invariants = vec![
        SimulationInvariant::Universal(UniversalInvariantKind::NoAmbientEffect),
        SimulationInvariant::ExtensionSemantic {
            service: crate::fabric::ReferenceSystemKind::TransactionalKeyValue,
            invariant_id: "transaction-version-monotonic".to_string(),
        },
    ];
    let observations = vec![observation(0, false), observation(1, true)];

    let passing = [local_result(
        "transaction-version-monotonic",
        crate::protocol_oracle::OracleVerdict::Pass,
    )];
    let results = evaluate_invariants(&invariants, &observations, &passing);

    assert_eq!(results.len(), invariants.len());
    assert!(!results[0].passed);
    assert_eq!(results[0].first_failure_sequence, Some(1));
    assert!(results[1].passed);
    assert_eq!(results[1].first_failure_sequence, None);
}

// r[verify molten.fabric_simulation.oracle_independence]
#[test]
fn an_extension_invariant_is_decided_by_the_oracle_never_by_a_self_report() {
    let invariants = vec![SimulationInvariant::ExtensionSemantic {
        service: crate::fabric::ReferenceSystemKind::TransactionalKeyValue,
        invariant_id: "transaction-version-monotonic".to_string(),
    }];
    let observations = vec![observation(0, false), observation(1, false)];
    let witness = crate::protocol_oracle::FailureWitness {
        run_sequence: 1,
        participant: "node-a".to_string(),
        scheduler_choice_ref: content_ref('e'),
        projection_ref: content_ref('f'),
        other_projection_ref: None,
    };
    let failed = [local_result(
        "transaction-version-monotonic",
        crate::protocol_oracle::OracleVerdict::Fail(witness),
    )];
    let results = evaluate_invariants(&invariants, &observations, &failed);
    assert!(!results[0].passed);
    assert_eq!(results[0].first_failure_sequence, Some(1));

    let unsupported = evaluate_invariants(&invariants, &observations, &[]);
    assert!(!unsupported[0].passed, "a rule the oracle does not evaluate never passes");
    let incomplete = [local_result(
        "transaction-version-monotonic",
        crate::protocol_oracle::OracleVerdict::Incomplete,
    )];
    assert!(!evaluate_invariants(&invariants, &observations, &incomplete)[0].passed);
}

#[test]
fn claim_ladder_denies_live_promotion_with_only_simulation_evidence() {
    let evidence = ClaimEvidence {
        profile: SimulationClaimProfile::DeterministicWholeSystem,
        implementation_ref: content_ref('a'),
        environment_ref: None,
        adapter_refs: vec![content_ref('b')],
        lifecycle_ref: None,
        fault_ref: None,
        operator_ref: None,
    };

    let denied = evaluate_claim_promotion(
        SimulationClaimProfile::DeterministicWholeSystem,
        SimulationClaimProfile::MultiProcessLive,
        &evidence,
    );

    assert!(!denied.admitted);
    assert!(denied.missing_evidence.contains(&"profile-specific-evidence"));
    assert!(denied.missing_evidence.contains(&"environment-evidence"));
    assert!(denied.missing_evidence.contains(&"lifecycle-evidence"));
    assert!(denied.missing_evidence.contains(&"operator-evidence"));
}

#[test]
fn shrinker_reruns_candidates_and_keeps_only_fingerprint_reproducing_worlds() {
    let world = valid_world();
    let fingerprint = FailureFingerprint {
        decision: SimulationDecision::InvariantFailed,
        failed_invariants: vec!["extension:transactional-key-value:fixture".to_string()],
        first_failure_sequence: Some(0),
        fingerprint_ref: content_ref('a'),
    };
    let reproduces = |manifest: &SimulatedWorldManifest| {
        manifest.workload.iter().any(|step| step.node_id == "node-a") && manifest.faults.len() <= 1
    };

    let shrunk =
        shrink_simulation_failure(&world, |candidate| reproduces(&candidate.manifest).then(|| fingerprint.clone()))
            .expect("causal rerun shrink");

    assert!(shrunk.failure_preserved);
    assert!(shrunk.removed_workload_steps > 0);
    assert_eq!(shrunk.world.workload.len(), 1);
    assert_eq!(shrunk.world.workload[0].node_id, "node-a");
    assert!(shrunk.world.faults.is_empty());
    assert!(admit_simulated_world(&shrunk.world).is_ok());
}

#[test]
fn shrinker_denies_worlds_whose_failure_does_not_reproduce() {
    let world = valid_world();

    let denied = shrink_simulation_failure(&world, |_| None).expect_err("non-reproducing world must deny");

    assert_eq!(denied, ShrinkIssue::OriginalFailureNotReproduced);
}

#[test]
fn failure_fingerprints_bind_decision_invariants_and_first_failure() {
    let failing = SimulationRunSummary {
        decision: SimulationDecision::InvariantFailed,
        choice_records: Vec::new(),
        invariant_results: vec![
            InvariantResult {
                invariant: SimulationInvariant::Universal(UniversalInvariantKind::NoAmbientEffect),
                passed: true,
                first_failure_sequence: None,
            },
            InvariantResult {
                invariant: SimulationInvariant::ExtensionSemantic {
                    service: crate::fabric::ReferenceSystemKind::TransactionalKeyValue,
                    invariant_id: "fixture-failure".to_string(),
                },
                passed: false,
                first_failure_sequence: Some(2),
            },
        ],
        final_state_refs: Vec::new(),
        first_divergence: None,
        resource_units: 4,
        virtual_ticks: 8,
    };
    let passing = SimulationRunSummary {
        decision: SimulationDecision::Pass,
        invariant_results: failing.invariant_results.clone(),
        ..failing.clone()
    };

    let fingerprint = failure_fingerprint(&failing).expect("failing summary has a fingerprint");

    assert_eq!(fingerprint.decision, SimulationDecision::InvariantFailed);
    assert_eq!(fingerprint.failed_invariants, vec!["extension:transactional-key-value:fixture-failure".to_string()]);
    assert_eq!(fingerprint.first_failure_sequence, Some(2));
    assert!(fingerprint.fingerprint_ref.starts_with("blake3:"));
    assert_eq!(failure_fingerprint(&passing), None);
}

fn failing_summary(failed_invariant_ids: &[&str]) -> SimulationRunSummary {
    SimulationRunSummary {
        decision: SimulationDecision::InvariantFailed,
        choice_records: Vec::new(),
        invariant_results: failed_invariant_ids
            .iter()
            .map(|invariant_id| InvariantResult {
                invariant: SimulationInvariant::ExtensionSemantic {
                    service: crate::fabric::ReferenceSystemKind::TransactionalKeyValue,
                    invariant_id: (*invariant_id).to_string(),
                },
                passed: false,
                first_failure_sequence: Some(2),
            })
            .collect(),
        final_state_refs: Vec::new(),
        first_divergence: None,
        resource_units: 4,
        virtual_ticks: 8,
    }
}

#[test]
fn failure_fingerprints_frame_invariants_so_joined_ids_cannot_collide() {
    // r[verify molten.fabric_simulation.collision_free_workload_and_complete_comparison]
    let two = failure_fingerprint(&failing_summary(&["a", "b"])).expect("two failures fingerprint");
    let joined = failure_fingerprint(&failing_summary(&["a|extension:transactional-key-value:b"]))
        .expect("joined failure fingerprint");
    assert_eq!(two.failed_invariants.join("|"), joined.failed_invariants.join("|"));
    assert_ne!(two.fingerprint_ref, joined.fingerprint_ref);

    let duplicated = failure_fingerprint(&failing_summary(&["b", "a", "b"])).expect("duplicate failures fingerprint");
    assert_eq!(duplicated.failed_invariants, two.failed_invariants);
    assert_eq!(duplicated.fingerprint_ref, two.fingerprint_ref);
}

#[test]
fn framed_digest_pins_length_prefixed_field_encoding() {
    // r[verify molten.fabric_simulation.collision_free_workload_and_complete_comparison]
    let mut framed = framing::FramedDigest::new("molten.fabric-simulation.test-framing");
    framed.text("ab");
    framed.count(3);
    framed.optional_text(None);
    framed.optional_number(Some(7));
    let mut expected = blake3::Hasher::new_derive_key("molten.fabric-simulation.test-framing");
    for (length, field) in [
        (2_u64, &b"ab"[..]),
        (8, &[0, 0, 0, 0, 0, 0, 0, 3][..]),
        (4, &b"none"[..]),
        (4, &b"some"[..]),
        (8, &[0, 0, 0, 0, 0, 0, 0, 7][..]),
    ] {
        expected.update(&length.to_be_bytes());
        expected.update(field);
    }
    assert_eq!(framed.content_ref(), format!("blake3:{}", expected.finalize().to_hex()));
}

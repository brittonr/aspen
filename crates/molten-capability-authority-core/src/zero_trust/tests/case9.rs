//! Zero-Trust `t9` `.npkg v3` decision-gate bundle admission and parity tests.

use alloc::string::ToString;

use super::*;

fn sample_valid_bundle(kernel_digest: &str) -> DecisionGateNpkgV3Bundle {
    let proof_bytes = b"NLD1-lean435-anti-lockout-and-non-escalation-transcript".to_vec();
    DecisionGateNpkgV3Bundle {
        schema: molten_core::fabric_transport::hybrid_pq::NPKG_V3_BUNDLE_SCHEMA.to_string(),
        artifact_kind: molten_core::fabric_transport::hybrid_pq::BundleArtifactKind::NpkgV3,
        bundle_digest_ref: b3('2'),
        proof_format_magic: molten_core::fabric_transport::hybrid_pq::NPKG_V3_PROOF_MAGIC.to_string(),
        proof_digest_ref: compute_nld1_proof_digest_ref(&proof_bytes),
        proof_bytes,
        lean_kernel_version: molten_core::fabric_transport::hybrid_pq::NO_STD_LEAN_KERNEL_VERSION.to_string(),
        lean_kernel_digest_ref: kernel_digest.to_string(),
        arch_slices: alloc::vec![
            molten_core::fabric_transport::hybrid_pq::TargetArchSlice::X86_64,
            molten_core::fabric_transport::hybrid_pq::TargetArchSlice::Aarch64
        ],
        proved_theorems: REQUIRED_DECISION_GATE_LEAN_THEOREMS.iter().map(|s| (*s).to_string()).collect(),
    }
}

fn assert_npkg_negative_cases(
    controller: &mut DecisionGateKernelController,
    valid_bundle: &DecisionGateNpkgV3Bundle,
    kernel_digest: &str,
    kernel_port: &TestLeanKernelPort,
) {
    // Negative 2: Unproved .unpkg bundle denies fail-closed without replacing active kernel!
    let mut unpkg = valid_bundle.clone();
    unpkg.artifact_kind = molten_core::fabric_transport::hybrid_pq::BundleArtifactKind::UnpkgUnproved;
    assert_eq!(
        controller.try_activate(&unpkg, kernel_digest, kernel_port),
        Err(NpkgGateError::UnprovedUnpkgRejected)
    );
    assert_eq!(
        controller.active_bundle().map(AdmittedDecisionGateBundle::bundle_digest_ref),
        Some(b3('2').as_str())
    );
    assert!(controller.static_break_glass_recovery_available());

    // Negative 3: Tampered NLD1 proof bytes deny fail-closed!
    let mut tampered = valid_bundle.clone();
    tampered.proof_bytes[0] ^= 0xFF;
    assert_eq!(
        controller.try_activate(&tampered, kernel_digest, kernel_port),
        Err(NpkgGateError::TamperedNld1Proof)
    );

    // Negative 4: Missing Anti-Lockout theorem denies fail-closed!
    let missing_thm_port = TestLeanKernelPort {
        elapsed_us: 1_200,
        drop_theorem: Some("aspen.authority.anti_lockout_break_glass_local_recovery"),
    };
    assert_eq!(
        controller.try_activate(valid_bundle, kernel_digest, &missing_thm_port),
        Err(NpkgGateError::MissingRequiredLeanTheorem("aspen.authority.anti_lockout_break_glass_local_recovery"))
    );

    // Negative 5: Replay budget exceeded denies fail-closed!
    let slow_port = TestLeanKernelPort {
        elapsed_us: molten_core::fabric_transport::hybrid_pq::MAX_NLD1_REPLAY_BUDGET_US + 1,
        drop_theorem: None,
    };
    assert_eq!(
        controller.try_activate(valid_bundle, kernel_digest, &slow_port),
        Err(NpkgGateError::Nld1ReplayBudgetExceeded {
            elapsed_us: molten_core::fabric_transport::hybrid_pq::MAX_NLD1_REPLAY_BUDGET_US + 1,
            max_us: molten_core::fabric_transport::hybrid_pq::MAX_NLD1_REPLAY_BUDGET_US,
        })
    );
}

// r[verify molten.authority.npkg_v3_decision_gate_lowering]
#[test]
fn t9_npkg_v3_decision_gate_admits_proved_bundle_verifies_parity_and_denies_unpkg_or_tamper() {
    let kernel_digest = b3('1');
    let valid_bundle = sample_valid_bundle(&kernel_digest);
    let kernel_port = TestLeanKernelPort {
        elapsed_us: 1_200,
        drop_theorem: None,
    };

    // Unwired NoStdLeanKernel port denies fail-closed.
    assert_eq!(
        admit_decision_gate_npkg_v3_bundle(&valid_bundle, &kernel_digest, &UnwiredNoStdLeanKernelPort),
        Err(NpkgGateError::UnwiredLeanKernelPort)
    );

    // Positive: Activate verified .npkg v3 bundle and verify Rust-vs-.npkg v3 decision parity!
    let mut controller = DecisionGateKernelController::new();
    let active = controller
        .try_activate(&valid_bundle, &kernel_digest, &kernel_port)
        .expect("valid .npkg v3 bundle admits")
        .clone();
    assert!(active.receipt().within_target_budget);
    assert_eq!(active.receipt().non_claims, NPKG_V3_DECISION_GATE_NON_CLAIMS);
    verify_rust_vs_npkg_decision_parity(&active, &MatchingLoweredEvaluator).expect("exact parity");

    // Negative 1: Divergent lowered evaluator denies with exact DecisionParityDivergence.
    assert_eq!(
        verify_rust_vs_npkg_decision_parity(&active, &DivergentLoweredEvaluator),
        Err(NpkgGateError::DecisionParityDivergence {
            probe_id: "lease-over-ttl-901s",
            expected: DecisionGateOutcome::Deny,
            actual: DecisionGateOutcome::Admit,
        })
    );

    assert_npkg_negative_cases(&mut controller, &valid_bundle, &kernel_digest, &kernel_port);
}

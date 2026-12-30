//! Zero-Trust `t6` & `t8` two-phase `Audit -> Enforce` rollout and offline break-glass tests.

use alloc::string::ToString;

use super::*;

fn assert_promotion_denials(
    machine: &mut ZeroTrustRolloutMachine,
    clean_soak: &AuditSoakReceipt,
    drill_witness: &VerifiedBreakGlassDrillWitness,
    now_secs: u64,
) {
    // Negative 1: Missing break-glass drill denies Enforce promotion; cohort remains in Audit!
    assert_eq!(
        machine.promote_to_enforce(&PromoteToEnforceRequest {
            soak_receipt: Some(clean_soak),
            threshold_waiver: None,
            break_glass_drill: None,
            now_secs,
        }),
        Err(RolloutTransitionError::MissingBreakGlassDrillWitness)
    );
    assert_eq!(machine.phase(), RolloutPhase::Audit);

    // Negative 2: Missing soak receipt denies Enforce promotion.
    assert_eq!(
        machine.promote_to_enforce(&PromoteToEnforceRequest {
            soak_receipt: None,
            threshold_waiver: None,
            break_glass_drill: Some(drill_witness),
            now_secs,
        }),
        Err(RolloutTransitionError::MissingAuditSoakReceipt)
    );

    // Negative 3: Unmigrated critical callers without 2-of-4 waiver denies Enforce promotion.
    let mut dirty_soak = clean_soak.clone();
    dirty_soak.unmigrated_critical_callers = 2;
    assert_eq!(
        machine.promote_to_enforce(&PromoteToEnforceRequest {
            soak_receipt: Some(&dirty_soak),
            threshold_waiver: None,
            break_glass_drill: Some(drill_witness),
            now_secs,
        }),
        Err(RolloutTransitionError::UnmigratedCriticalCallersRequireThresholdWaiver { count: 2 })
    );
}

fn assert_enforce_surfaces_and_rollback(machine: &mut ZeroTrustRolloutMachine, now_secs: u64) {
    // In Enforce, legacy loopback HTTP, standing credentials, classical-only, and .unpkg ALL deny!
    for surface in [
        LegacySurfaceKind::LoopbackHttp,
        LegacySurfaceKind::StandingCredential,
        LegacySurfaceKind::ClassicalOnlyHandshake,
        LegacySurfaceKind::UnprovedUnpkgBundle,
        LegacySurfaceKind::SingleKeyRootAuthority,
    ] {
        assert!(matches!(
            machine.evaluate_legacy_surface(surface, "caller-1"),
            LegacySurfaceEvaluation::EnforcedDenied(ref r) if r.decision == "deny-enforced"
        ));
    }

    // Controlled emergency rollback via 2-of-4 threshold witness transitions Enforce -> Audit.
    let rollback_claim = ThresholdRootApprovalClaim {
        action: ThresholdRootAction::RolloutEmergencyRollback,
        cohort_id: "prod-fleet-a".to_string(),
        target_generation: 9,
        primary_pocket_anchor: RootCustodyDomain::IphoneSecureEnclaveFaceId,
        participating_domains: alloc::vec![
            RootCustodyDomain::IphoneSecureEnclaveFaceId,
            RootCustodyDomain::PhysicalFido2YubiKey,
        ],
        quorum_receipt_ref: b3('d'),
        recorded_at_secs: now_secs,
    };
    let rollback_witness = admit_threshold_root_quorum_witness(&rollback_claim, &TestThresholdVerifier, now_secs + 10)
        .expect("2-of-4 rollback witness");
    let rolled_back = machine
        .emergency_rollback_to_audit(RolloutRollbackAuthorization::ThresholdQuorum(&rollback_witness), now_secs + 10)
        .expect("emergency rollback succeeds");
    assert_eq!(machine.phase(), RolloutPhase::Audit);
    assert_eq!(rolled_back.to_phase, RolloutPhase::Audit);
}

// r[verify molten.authority.two_phase_audit_to_enforce_rollout]
// r[verify molten.authority.threshold_root_and_break_glass_recovery]
#[test]
fn t6_t8_two_phase_audit_to_enforce_requires_clean_soak_and_offline_break_glass_drill_with_rollback() {
    let now_secs = 1_700_000_000;
    let policy = ZeroTrustRolloutPolicy {
        cohort_id: "prod-fleet-a".to_string(),
        target_generation: 9,
        min_soak_duration_secs: 3_600,
        max_receipt_age_secs: 86_400,
    };
    let mut machine = ZeroTrustRolloutMachine::new(policy).expect("init in Audit");
    assert_eq!(machine.phase(), RolloutPhase::Audit);
    assert!(matches!(
        machine.evaluate_legacy_surface(LegacySurfaceKind::LoopbackHttp, "caller-1"),
        LegacySurfaceEvaluation::ShadowAuditAllowed(ref r) if r.decision == "shadow-audit"
    ));

    let clean_soak = AuditSoakReceipt {
        cohort_id: "prod-fleet-a".to_string(),
        target_generation: 9,
        soak_duration_secs: 7_200,
        unmigrated_critical_callers: 0,
        recorded_at_secs: now_secs - 60,
        receipt_ref: b3('a'),
    };
    let drill_claim = BreakGlassDrillReceiptClaim {
        node_id: "node-01".to_string(),
        cohort_id: "prod-fleet-a".to_string(),
        target_generation: 9,
        receipt_ref: b3('b'),
        capability_ref: b3('c'),
        recovery_method: "offline-2-of-4-shares".to_string(),
        ttl_secs: 300,
        is_delegable: false,
        requires_network: false,
        requires_raft_quorum: false,
        mandatory_kek_rotation_required: true,
        recorded_at_secs: now_secs - 120,
    };

    // Unwired break-glass verifier denies fail-closed; online drill receipt denies fail-closed!
    assert_eq!(
        verify_break_glass_drill_receipt(&drill_claim, &UnwiredBreakGlassDrillVerifier, now_secs),
        Err(ThresholdWitnessError::UnwiredBreakGlassDrillVerifier)
    );
    let mut online_drill = drill_claim.clone();
    online_drill.requires_network = true;
    assert_eq!(
        verify_break_glass_drill_receipt(&online_drill, &TestBreakGlassVerifier, now_secs),
        Err(ThresholdWitnessError::BreakGlassViolatesOfflineInvariant)
    );

    let drill_witness =
        verify_break_glass_drill_receipt(&drill_claim, &TestBreakGlassVerifier, now_secs).expect("valid offline drill");
    assert_promotion_denials(&mut machine, &clean_soak, &drill_witness, now_secs);

    // Positive: Both clean soak AND verified offline break-glass drill promote Audit -> Enforce!
    let promoted = machine
        .promote_to_enforce(&PromoteToEnforceRequest {
            soak_receipt: Some(&clean_soak),
            threshold_waiver: None,
            break_glass_drill: Some(&drill_witness),
            now_secs,
        })
        .expect("valid prerequisites promote to Enforce");
    assert_eq!(machine.phase(), RolloutPhase::Enforce);
    assert_eq!(promoted.from_phase, RolloutPhase::Audit);
    assert_eq!(promoted.to_phase, RolloutPhase::Enforce);
    assert_eq!(promoted.soak_receipt_ref.as_deref(), Some(clean_soak.receipt_ref.as_str()));
    assert_eq!(promoted.break_glass_drill_witness_ref.as_deref(), Some(drill_witness.witness_ref()));

    assert_enforce_surfaces_and_rollback(&mut machine, now_secs);
}

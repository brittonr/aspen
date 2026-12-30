//! Vault Break-Glass -> Authority Drill Witness -> ZeroTrustRolloutMachine integration tests.

use molten_capability_authority_core::zero_trust::ThresholdApprovalVerifierPort;

use super::super::*;

struct TestWiredThresholdVerifier;

impl ThresholdApprovalVerifierPort for TestWiredThresholdVerifier {
    fn is_threshold_verifier_wired(&self) -> bool {
        true
    }

    fn verify_threshold_quorum(
        &self,
        _claim: &molten_capability_authority_core::zero_trust::ThresholdRootApprovalClaim,
        _now_secs: u64,
    ) -> core::result::Result<(), molten_capability_authority_core::zero_trust::ThresholdWitnessError> {
        Ok(())
    }
}

fn execute_offline_break_glass_drill(
    bg_adapter: &mut HostBreakGlassLocalAdapter,
    shares: &[molten_vault_core::DomainAssignedKekShare],
    now_secs: u64,
) -> HostBreakGlassDrillExecution {
    bg_adapter
        .execute_drill_and_mint_witness(
            "cohort-home",
            &molten_vault_core::BreakGlassRecoveryRequest {
                actor: String::from("britton"),
                reason: String::from("pre-enforce-offline-recovery-drill"),
                requested_scopes: vec![
                    molten_vault_core::BreakGlassRecoveryScope::Unseal,
                    molten_vault_core::BreakGlassRecoveryScope::Repair,
                ],
                requested_ttl_secs: 600,
                is_delegation_requested: false,
                prev_audit_receipt_ref: bg_adapter.prev_audit_receipt_ref(),
                now_ms: now_secs * 1_000,
                proof: molten_vault_core::BreakGlassRecoveryProof::OfflineTwoOfFourShares {
                    shares: vec![shares[2].clone(), shares[3].clone()],
                },
            },
            &molten_vault_core::BreakGlassRecoveryPorts::fail_closed_unwired(),
            now_secs + 10,
        )
        .expect("offline 2-of-4 break-glass drill verifies and mints canonical witness")
}

fn assert_tampered_chain_and_key_drift_denied(
    bg_adapter: &HostBreakGlassLocalAdapter,
    drill_exec: &HostBreakGlassDrillExecution,
    kek: &molten_vault_core::ClusterKek,
    now_secs: u64,
) {
    let mut tampered_chain = bg_adapter.audit_chain().to_vec();
    tampered_chain[0].reason = String::from("tampered-reason");
    let fake_key = molten_vault_core::CapabilityAuthorityKey::from_bytes([0x11; 32]);
    let tamper_err = HostBreakGlassLocalAdapter::verify_audit_chain_and_mint_witness_for_test(
        "cohort-home",
        &tampered_chain,
        &drill_exec.vault_outcome.capability,
        &fake_key,
        now_secs + 10,
    )
    .expect_err("tampered audit chain must deny");
    assert!(matches!(
        tamper_err,
        HostBreakGlassError::AuthorityWitness(
            molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(_)
        )
    ));

    let forged_mac_err = HostBreakGlassLocalAdapter::verify_audit_chain_and_mint_witness_for_test(
        "cohort-home",
        bg_adapter.audit_chain(),
        &drill_exec.vault_outcome.capability,
        &fake_key,
        now_secs + 10,
    )
    .expect_err("wrong capability MAC key must deny");
    assert!(matches!(
        forged_mac_err,
        HostBreakGlassError::AuthorityWitness(
            molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(ref msg)
        ) if msg.contains("capability token verification failed")
    ));

    let exact_derived = molten_vault_core::CapabilityAuthorityKey::from_bytes(
        molten_preserves_core::kamacite_v2::domain_blake3_bytes(rescue::RECOVERY_CAP_KEY_CONTEXT, kek.as_bytes()),
    );
    assert!(
        HostBreakGlassLocalAdapter::verify_audit_chain_and_mint_witness_for_test(
            "cohort-home",
            bg_adapter.audit_chain(),
            &drill_exec.vault_outcome.capability,
            &exact_derived,
            now_secs + 10,
        )
        .is_ok()
    );
    let drifted_derived =
        molten_vault_core::CapabilityAuthorityKey::from_bytes(molten_preserves_core::kamacite_v2::domain_blake3_bytes(
            "aspen.vault.break-glass-local-recovery-cap.v2",
            kek.as_bytes(),
        ));
    let drift_err = HostBreakGlassLocalAdapter::verify_audit_chain_and_mint_witness_for_test(
        "cohort-home",
        bg_adapter.audit_chain(),
        &drill_exec.vault_outcome.capability,
        &drifted_derived,
        now_secs + 10,
    )
    .expect_err("drifted RECOVERY_CAP_KEY_CONTEXT must fail capability MAC");
    assert!(matches!(
        drift_err,
        HostBreakGlassError::AuthorityWitness(
            molten_capability_authority_core::zero_trust::ThresholdWitnessError::VerifierDenied(ref msg)
        ) if msg.contains("capability token verification failed")
    ));
}

fn assert_rollout_promotion_and_rollback(
    controller: &mut HostZeroTrustRolloutController,
    drill_witness: &VerifiedBreakGlassDrillWitness,
    now_secs: u64,
) {
    assert_eq!(
        controller.promote_to_enforce(&PromoteToEnforceRequest {
            soak_receipt: None,
            threshold_waiver: None,
            break_glass_drill: Some(drill_witness),
            now_secs: now_secs + 20,
        }),
        Err(RolloutTransitionError::MissingAuditSoakReceipt)
    );
    let clean_soak = AuditSoakReceipt {
        cohort_id: String::from("cohort-home"),
        target_generation: 7,
        soak_duration_secs: 120,
        unmigrated_critical_callers: 0,
        recorded_at_secs: now_secs,
        receipt_ref: super::REF_C.to_owned(),
    };
    assert_eq!(
        controller.promote_to_enforce(&PromoteToEnforceRequest {
            soak_receipt: Some(&clean_soak),
            threshold_waiver: None,
            break_glass_drill: None,
            now_secs: now_secs + 20,
        }),
        Err(RolloutTransitionError::MissingBreakGlassDrillWitness)
    );

    let promo = controller
        .promote_to_enforce(&PromoteToEnforceRequest {
            soak_receipt: Some(&clean_soak),
            threshold_waiver: None,
            break_glass_drill: Some(drill_witness),
            now_secs: now_secs + 20,
        })
        .expect("Audit -> Enforce succeeds");
    assert_eq!(promo.to_phase, RolloutPhase::Enforce);
    assert_eq!(controller.phase(), RolloutPhase::Enforce);
    assert_eq!(
        controller
            .check_local_listener_binding(molten_core::fabric_transport::LocalListenerBindingKind::LoopbackHttpLegacy),
        Err(molten_core::fabric_transport::LocalPeerCredIssue::LoopbackHttpForbiddenInEnforce)
    );
    assert!(matches!(
        controller.evaluate_legacy_surface(LegacySurfaceKind::StandingCredential, "old-svc"),
        LegacySurfaceEvaluation::EnforcedDenied(_)
    ));

    let rollback_witness = molten_capability_authority_core::zero_trust::admit_threshold_root_quorum_witness(
        &molten_capability_authority_core::zero_trust::ThresholdRootApprovalClaim {
            action: molten_capability_authority_core::zero_trust::ThresholdRootAction::RolloutEmergencyRollback,
            cohort_id: String::from("cohort-home"),
            target_generation: 7,
            primary_pocket_anchor:
                molten_capability_authority_core::zero_trust::RootCustodyDomain::IphoneSecureEnclaveFaceId,
            participating_domains: vec![
                molten_capability_authority_core::zero_trust::RootCustodyDomain::IphoneSecureEnclaveFaceId,
                molten_capability_authority_core::zero_trust::RootCustodyDomain::PhysicalFido2YubiKey,
            ],
            quorum_receipt_ref: super::REF_D.to_owned(),
            recorded_at_secs: now_secs + 25,
        },
        &TestWiredThresholdVerifier,
        now_secs + 30,
    )
    .expect("canonical 2-of-4 rollback witness");
    let rb = controller
        .emergency_rollback_to_audit(RolloutRollbackAuthorization::ThresholdQuorum(&rollback_witness), now_secs + 30)
        .expect("emergency rollback succeeds");
    assert_eq!(rb.to_phase, RolloutPhase::Audit);
    assert_eq!(controller.phase(), RolloutPhase::Audit);
}

// r[verify molten.authority.threshold_root_and_break_glass_recovery]
// r[verify molten.authority.two_phase_audit_to_enforce_rollout]
#[test]
fn host_break_glass_vault_machine_mints_canonical_witness_and_drives_rollout_machine() {
    let dir = cap_tempfile::tempdir(cap_std::ambient_authority()).expect("cap tempdir");
    let kek = molten_vault_core::ClusterKek::from_bytes([0x5A; 32]);
    let shares = molten_vault_core::split_root_kek_two_of_four(&kek, &[0xAB; 32]).expect("split 2-of-4 KEK");
    let anchor = molten_vault_core::SealedLocalRecoveryAnchor {
        schema: molten_vault_core::SEALED_LOCAL_RECOVERY_ANCHOR_SCHEMA.to_owned(),
        node_id: String::from("node-alpha"),
        generation: 7,
        kek_commitment_blake3: super::hex_32(&molten_vault_core::compute_kek_commitment(kek.as_bytes())),
        admitted_hardware_keys: Vec::new(),
    };

    let mut bg_adapter =
        HostBreakGlassLocalAdapter::new(anchor, Some(dir.open_dir(".").expect("open dir"))).expect("adapter init");
    assert!(!bg_adapter.requires_network());
    assert!(!bg_adapter.requires_raft_quorum());

    let mut controller = HostZeroTrustRolloutController::new(ZeroTrustRolloutPolicy {
        cohort_id: String::from("cohort-home"),
        target_generation: 7,
        min_soak_duration_secs: 60,
        max_receipt_age_secs: 3_600,
    })
    .expect("rollout controller starts in Audit");
    assert_eq!(controller.phase(), RolloutPhase::Audit);
    assert_eq!(
        controller.local_transport_mode(),
        molten_core::fabric_transport::LocalTransportEnforcementMode::Audit
    );
    assert!(matches!(
        controller.evaluate_legacy_surface(LegacySurfaceKind::LoopbackHttp, "legacy-ctl"),
        LegacySurfaceEvaluation::ShadowAuditAllowed(_)
    ));
    assert!(
        controller
            .check_local_listener_binding(molten_core::fabric_transport::LocalListenerBindingKind::LoopbackHttpLegacy)
            .is_ok()
    );

    let now_secs = 1_700_000_200_u64;
    let drill_exec = execute_offline_break_glass_drill(&mut bg_adapter, &shares, now_secs);
    assert!(dir.exists(HOST_BREAK_GLASS_PENDING_LOG));
    assert_eq!(bg_adapter.audit_chain().len(), 1);

    assert_tampered_chain_and_key_drift_denied(&bg_adapter, &drill_exec, &kek, now_secs);
    assert_rollout_promotion_and_rollback(&mut controller, &drill_exec.drill_witness, now_secs);
}

fn worker_attack_observation() -> molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
    molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
        window_ref: crate::helpers::REF_WINDOW.to_owned(),
        window_status: molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus::Complete,
        observed_at_tick: 100,
        unit_name: String::from("worker-a.service"),
        cgroup_path: String::from("system.slice/worker-a.service"),
        spoofable_comm: String::from("worker-a"),
        executable_path: String::from("/tmp/rogue"),
        expected_binary_digest_ref: Some(crate::helpers::REF_EXPECTED_BIN.to_owned()),
        observed_binary_digest_ref: Some(crate::helpers::REF_TAMPERED_BIN.to_owned()),
        is_anomaly_flagged: true,
        active_lease_refs: vec![String::from("cap-1")],
        active_session_refs: Vec::new(),
        active_stream_refs: Vec::new(),
        active_assertion_refs: Vec::new(),
    }
}

fn verified_rescue_observation() -> molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
    molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
        window_ref: crate::helpers::REF_WINDOW.to_owned(),
        window_status: molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus::Complete,
        observed_at_tick: 100,
        unit_name: String::from("emergency.service"),
        cgroup_path: String::from("system.slice/emergency.service"),
        spoofable_comm: String::from("sh"),
        executable_path: String::from("/nix/store/0123456789abcdef0123456789abcdef-local-emergency-console/bin/sh"),
        expected_binary_digest_ref: Some(crate::helpers::REF_RESCUE_BIN.to_owned()),
        observed_binary_digest_ref: Some(crate::helpers::REF_RESCUE_BIN.to_owned()),
        is_anomaly_flagged: true,
        active_lease_refs: Vec::new(),
        active_session_refs: Vec::new(),
        active_stream_refs: Vec::new(),
        active_assertion_refs: Vec::new(),
    }
}

fn assert_boundary_rejections(
    policy: &molten_service_fsm_core::auto_containment::AdmittedAutoContainmentPolicy,
    attack: &molten_service_fsm_core::auto_containment::EbpfContainmentObservation,
    plan: &molten_service_fsm_core::auto_containment::ContainmentActionPlan,
) {
    let mut partial_obs = attack.clone();
    partial_obs.window_status = molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus::PartialLossy;
    assert_eq!(
        crate::helpers::seal_default(policy, &partial_obs, plan, 12),
        Err(molten_world_replay::forensic_capsule::ForensicCapsuleError::IncompleteObservationWindow)
    );

    assert_eq!(
        molten_world_replay::forensic_capsule::seal_redacted_forensic_capsule(
            &molten_world_replay::forensic_capsule::ForensicCapsuleSealInput {
                policy,
                observation: attack,
                plan,
                revocation_receipt_ref: crate::helpers::REF_EVIDENCE,
                observed_revocation_ms: 12,
                mutated_bpf_loader_state: true,
            }
        ),
        Err(molten_world_replay::forensic_capsule::ForensicCapsuleError::BpfLoaderMutationDetected)
    );

    assert_eq!(
        crate::helpers::seal_default(policy, attack, plan, 101),
        Err(molten_world_replay::forensic_capsule::ForensicCapsuleError::RevocationSloExceeded {
            observed_ms: 101,
            limit_ms: 100,
        })
    );
}

// r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
// r[verify linux_ebpf_observability.protected_rescue_allowlist]
#[test]
fn planted_negatives_reject_verified_rescue_secrets_bpf_mutation_and_slo_breach() -> core::result::Result<(), String> {
    let policy = crate::helpers::sample_policy()?;
    let attack = worker_attack_observation();
    let plan = crate::helpers::evaluate_plan(&policy, &attack)?;

    let verified_rescue_obs = verified_rescue_observation();
    assert_eq!(
        crate::helpers::seal_default(&policy, &verified_rescue_obs, &plan, 10),
        Err(molten_world_replay::forensic_capsule::ForensicCapsuleError::ProtectedRescueTargetForbidden {
            rescue_id: "local-emergency-console",
        })
    );

    let mut secret_plan = plan.clone();
    secret_plan.target_unit = String::from("worker-a.service?token=SECRET");
    assert_eq!(
        crate::helpers::seal_default(&policy, &attack, &secret_plan, 12),
        Err(molten_world_replay::forensic_capsule::ForensicCapsuleError::SecretLeakDetected("target_unit"))
    );

    assert_boundary_rejections(&policy, &attack, &plan);
    Ok(())
}

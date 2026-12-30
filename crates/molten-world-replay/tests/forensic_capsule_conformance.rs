//! End-to-end conformance and Hegel property tests for continuous read-only eBPF auto-containment,
//! digest-pinned protected rescue allowlist exemption (all 7 entries), anti-evasion against
//! spoofed unit names, redacted `ReplayComplete` forensic capsule capture, and direct
//! `molten-retention-core` GC-root pinning (`Zero-Trust t11`, `t12`).
// r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
// r[verify linux_ebpf_observability.protected_rescue_allowlist]

use molten_retention_core::continuity_holds::RetentionAuthorityVerifierPort;

const REF_POLICY: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
const REF_AUTH: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
const REF_WINDOW: &str = "blake3:3333333333333333333333333333333333333333333333333333333333333333";
const REF_RESCUE_BIN: &str = "blake3:4444444444444444444444444444444444444444444444444444444444444444";
const REF_EXPECTED_BIN: &str = "blake3:5555555555555555555555555555555555555555555555555555555555555555";
const REF_TAMPERED_BIN: &str = "blake3:6666666666666666666666666666666666666666666666666666666666666666";
const REF_EVIDENCE: &str = "blake3:7777777777777777777777777777777777777777777777777777777777777777";
const REF_OWNER: &str = "blake3:8888888888888888888888888888888888888888888888888888888888888888";

struct TestRetentionVerifier;

impl RetentionAuthorityVerifierPort for TestRetentionVerifier {
    fn is_authority_verifier_wired(&self) -> bool {
        true
    }

    fn verify_retention_authority(
        &self,
        _claim: &molten_retention_core::continuity_holds::RetentionAuthorityClaim,
        _now_tick: u64,
    ) -> core::result::Result<(), molten_retention_core::continuity_holds::RetentionAuthorityError> {
        Ok(())
    }
}

fn sample_policy()
-> core::result::Result<molten_service_fsm_core::auto_containment::AdmittedAutoContainmentPolicy, String> {
    let pins = molten_service_fsm_core::auto_containment::PROTECTED_RESCUE_ALLOWLIST
        .iter()
        .map(|entry| molten_service_fsm_core::auto_containment::PinnedRescueBinaryDigest {
            rescue_id: entry.rescue_id.to_owned(),
            immutable_store_path: format!(
                "/nix/store/0123456789abcdef0123456789abcdef-{}{}",
                entry.rescue_id, entry.required_store_binary_suffix
            ),
            binary_digest_ref: REF_RESCUE_BIN.to_owned(),
        })
        .collect();
    molten_service_fsm_core::auto_containment::validate_auto_containment_policy_update(
        &molten_service_fsm_core::auto_containment::AutoContainmentPolicyUpdate {
            policy_ref: REF_POLICY.to_owned(),
            policy_authority_ref: REF_AUTH.to_owned(),
            is_enabled: true,
            is_override_builtin_rescue_requested: false,
            requested_allowlist_removals: Vec::new(),
            pinned_rescue_digests: pins,
            allow_mantle_store_prefix: true,
            revocation_slo_ms: 100,
        },
    )
    .map_err(|err| format!("policy admits: {err:?}"))
}

fn valid_grant() -> molten_service_fsm_core::auto_containment::ContainmentAuthorityGrant {
    molten_service_fsm_core::auto_containment::ContainmentAuthorityGrant {
        authority_ref: REF_AUTH.to_owned(),
        is_explicit_containment_authority: true,
        forbids_bpf_loader_mutation: true,
        granted_at_tick: 1,
        expires_at_tick: 1_000,
    }
}

fn evaluate_plan(
    policy: &molten_service_fsm_core::auto_containment::AdmittedAutoContainmentPolicy,
    obs: &molten_service_fsm_core::auto_containment::EbpfContainmentObservation,
) -> core::result::Result<molten_service_fsm_core::auto_containment::ContainmentActionPlan, String> {
    let decision =
        molten_service_fsm_core::auto_containment::evaluate_ebpf_containment(policy, Some(&valid_grant()), obs, 100)
            .map_err(|err| format!("eval: {err:?}"))?;
    match decision {
        molten_service_fsm_core::auto_containment::ContainmentDecision::QuarantineAndRevoke(plan) => Ok(*plan),
        other => Err(format!("expected QuarantineAndRevoke, got {other:?}")),
    }
}

// r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
// r[verify linux_ebpf_observability.protected_rescue_allowlist]
#[test]
fn end_to_end_forensic_capsule_seals_pins_and_blocks_unit_name_evasion() -> core::result::Result<(), String> {
    let policy = sample_policy()?;

    // 1. Standard rogue unit -> sealed & pinned in ContinuityRetentionLedger.
    let attack = molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
        window_ref: REF_WINDOW.to_owned(),
        window_status: molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus::Complete,
        observed_at_tick: 100,
        unit_name: String::from("rogue-workload.service"),
        cgroup_path: String::from("system.slice/rogue-workload.service"),
        spoofable_comm: String::from("BEGIN PRIVATE KEY"),
        executable_path: String::from("/tmp/dropper --password=SUPER_SECRET_VALUE"),
        expected_binary_digest_ref: Some(REF_EXPECTED_BIN.to_owned()),
        observed_binary_digest_ref: Some(REF_TAMPERED_BIN.to_owned()),
        is_anomaly_flagged: true,
        active_lease_refs: vec![String::from("cap-rogue-1")],
        active_session_refs: vec![String::from("sess-1")],
        active_stream_refs: vec![String::from("iroh-stream-99")],
        active_assertion_refs: vec![String::from("ds-assert-77")],
    };
    let plan = evaluate_plan(&policy, &attack)?;
    let sealed = molten_world_replay::forensic_capsule::seal_redacted_forensic_capsule(
        &molten_world_replay::forensic_capsule::ForensicCapsuleSealInput {
            policy: &policy,
            observation: &attack,
            plan: &plan,
            revocation_receipt_ref: REF_EVIDENCE,
            observed_revocation_ms: 9,
            mutated_bpf_loader_state: false,
        },
    )
    .expect("forensic capsule seals");

    assert!(!sealed.contains_raw_secrets_or_cmdline);
    let rendered = format!("{sealed:?}");
    assert!(!rendered.contains("SUPER_SECRET_VALUE"));
    assert!(!rendered.contains("BEGIN PRIVATE KEY"));
    assert!(!rendered.contains("/tmp/dropper"));

    // Pin directly in ContinuityRetentionLedger with canonical VerifiedRetentionAuthorityWitness!
    let mut ledger = molten_retention_core::continuity_holds::ContinuityRetentionLedger::new();
    let hold_name = molten_world_replay::forensic_capsule::forensic_capsule_hold_name(&sealed.capsule_ref);
    let owner_ref = molten_retention_core::continuity_holds::MantleCasBlobRef::parse(REF_OWNER, None, 0)
        .expect("owner")
        .blob_ref;
    let auth_grant_ref = molten_retention_core::continuity_holds::MantleCasBlobRef::parse(REF_AUTH, None, 0)
        .expect("auth")
        .blob_ref;
    let policy_ref = molten_retention_core::continuity_holds::MantleCasBlobRef::parse(REF_POLICY, None, 0)
        .expect("policy")
        .blob_ref;
    let evidence_ref = molten_retention_core::continuity_holds::MantleCasBlobRef::parse(REF_EVIDENCE, None, 0)
        .expect("ev")
        .blob_ref;
    let witness = molten_retention_core::continuity_holds::admit_retention_authority(
        &molten_retention_core::continuity_holds::RetentionAuthorityClaim {
            action: molten_retention_core::continuity_holds::RetentionAuthorityAction::RegisterHold,
            actor_ref: owner_ref,
            authority_grant_ref: auth_grant_ref,
            target_hold_name: hold_name,
            target_hold_ref: None,
            policy_refs: vec![policy_ref],
            evidence_refs: vec![evidence_ref],
            granted_at_tick: 1,
            expires_at_tick: 5_000,
        },
        &TestRetentionVerifier,
        100,
    )
    .expect("retention authority witness");
    let pin = molten_world_replay::forensic_capsule::pin_forensic_capsule_in_ledger(
        &mut ledger,
        &sealed,
        molten_world_replay::forensic_capsule::ForensicCapsulePinInput {
            authority_witness: witness,
            policy_refs: vec![REF_POLICY.to_owned()],
            now_tick: 100,
            hold_ttl_ticks: 3_600,
        },
    )
    .expect("pin forensic capsule in ledger");
    assert!(pin.is_pinned);

    // Canonical Preserves round-trip produces identical capsule_ref!
    let decoded_val =
        molten_preserves_shell::parse_canonical_bytes(&sealed.canonical_bytes).expect("parse canonical bytes");
    let verified = molten_world_replay::forensic_capsule::verify_forensic_capsule_value(&decoded_val)
        .expect("verify forensic capsule");
    assert_eq!(verified.capsule_ref, sealed.capsule_ref);
    assert_eq!(verified.replay_boundary_ref, sealed.replay_boundary_ref);

    // Host GC sweep MUST protect the pinned forensic capsule digest!
    let cap_cref = molten_retention_core::continuity_holds::MantleCasBlobRef::parse(&sealed.capsule_ref, None, 0)
        .expect("cap")
        .blob_ref;
    let other_cref = molten_retention_core::continuity_holds::MantleCasBlobRef::parse(REF_TAMPERED_BIN, None, 0)
        .expect("other")
        .blob_ref;
    let sweep = ledger.evaluate_sweep_candidates(&[cap_cref.clone(), other_cref.clone()]);
    assert_eq!(sweep.protected_refs, vec![cap_cref]);
    assert_eq!(sweep.sweep_eligible_refs, vec![other_cref]);

    // 2. Anti-evasion (#155 finding #2): an attacker naming its transient unit `getty@tty9.service` or
    //    `serial-getty@x.service` under `user.slice` WITHOUT the pinned `/nix/store/...` binary and
    //    digest MUST STILL be quarantined AND MUST STILL produce a sealed ReplayComplete capsule!
    let evader = molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
        window_ref: REF_WINDOW.to_owned(),
        window_status: molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus::Complete,
        observed_at_tick: 100,
        unit_name: String::from("getty@tty9.service"),
        cgroup_path: String::from("user.slice/user-1000.slice/getty@tty9.service"),
        spoofable_comm: String::from("agetty"),
        executable_path: String::from("/tmp/evil-agetty"),
        expected_binary_digest_ref: Some(REF_EXPECTED_BIN.to_owned()),
        observed_binary_digest_ref: Some(REF_TAMPERED_BIN.to_owned()),
        is_anomaly_flagged: true,
        active_lease_refs: vec![String::from("cap-evader-1")],
        active_session_refs: Vec::new(),
        active_stream_refs: Vec::new(),
        active_assertion_refs: Vec::new(),
    };
    let evader_plan = evaluate_plan(&policy, &evader)?;
    let evader_capsule = molten_world_replay::forensic_capsule::seal_redacted_forensic_capsule(
        &molten_world_replay::forensic_capsule::ForensicCapsuleSealInput {
            policy: &policy,
            observation: &evader,
            plan: &evader_plan,
            revocation_receipt_ref: REF_EVIDENCE,
            observed_revocation_ms: 8,
            mutated_bpf_loader_state: false,
        },
    )
    .expect("spoofed getty@tty9 unit MUST NOT evade forensic capture");
    assert_eq!(evader_capsule.redacted_unit_name, "getty@tty9.service");
    Ok(())
}

// r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
// r[verify linux_ebpf_observability.protected_rescue_allowlist]
#[test]
fn planted_negatives_reject_verified_rescue_secrets_bpf_mutation_and_slo_breach() -> core::result::Result<(), String> {
    let policy = sample_policy()?;
    let attack = molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
        window_ref: REF_WINDOW.to_owned(),
        window_status: molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus::Complete,
        observed_at_tick: 100,
        unit_name: String::from("worker-a.service"),
        cgroup_path: String::from("system.slice/worker-a.service"),
        spoofable_comm: String::from("worker-a"),
        executable_path: String::from("/tmp/rogue"),
        expected_binary_digest_ref: Some(REF_EXPECTED_BIN.to_owned()),
        observed_binary_digest_ref: Some(REF_TAMPERED_BIN.to_owned()),
        is_anomaly_flagged: true,
        active_lease_refs: vec![String::from("cap-1")],
        active_session_refs: Vec::new(),
        active_stream_refs: Vec::new(),
        active_assertion_refs: Vec::new(),
    };
    let plan = evaluate_plan(&policy, &attack)?;

    // 1. Verified, digest-pinned protected rescue binary MUST be refused quarantine capture!
    let verified_rescue_obs = molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
        window_ref: REF_WINDOW.to_owned(),
        window_status: molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus::Complete,
        observed_at_tick: 100,
        unit_name: String::from("emergency.service"),
        cgroup_path: String::from("system.slice/emergency.service"),
        spoofable_comm: String::from("sh"),
        executable_path: String::from("/nix/store/0123456789abcdef0123456789abcdef-local-emergency-console/bin/sh"),
        expected_binary_digest_ref: Some(REF_RESCUE_BIN.to_owned()),
        observed_binary_digest_ref: Some(REF_RESCUE_BIN.to_owned()),
        is_anomaly_flagged: true,
        active_lease_refs: Vec::new(),
        active_session_refs: Vec::new(),
        active_stream_refs: Vec::new(),
        active_assertion_refs: Vec::new(),
    };
    assert_eq!(
        molten_world_replay::forensic_capsule::seal_redacted_forensic_capsule(
            &molten_world_replay::forensic_capsule::ForensicCapsuleSealInput {
                policy: &policy,
                observation: &verified_rescue_obs,
                plan: &plan,
                revocation_receipt_ref: REF_EVIDENCE,
                observed_revocation_ms: 10,
                mutated_bpf_loader_state: false,
            }
        ),
        Err(molten_world_replay::forensic_capsule::ForensicCapsuleError::ProtectedRescueTargetForbidden {
            rescue_id: "local-emergency-console",
        })
    );

    // 2. Secret-bearing payload in plan unit denies with SecretLeakDetected!
    let mut secret_plan = plan.clone();
    secret_plan.target_unit = String::from("worker-a.service?token=SECRET");
    assert_eq!(
        molten_world_replay::forensic_capsule::seal_redacted_forensic_capsule(
            &molten_world_replay::forensic_capsule::ForensicCapsuleSealInput {
                policy: &policy,
                observation: &attack,
                plan: &secret_plan,
                revocation_receipt_ref: REF_EVIDENCE,
                observed_revocation_ms: 12,
                mutated_bpf_loader_state: false,
            }
        ),
        Err(molten_world_replay::forensic_capsule::ForensicCapsuleError::SecretLeakDetected("target_unit"))
    );

    // 3. Incomplete eBPF window denies with IncompleteObservationWindow!
    let mut partial_obs = attack.clone();
    partial_obs.window_status = molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus::PartialLossy;
    assert_eq!(
        molten_world_replay::forensic_capsule::seal_redacted_forensic_capsule(
            &molten_world_replay::forensic_capsule::ForensicCapsuleSealInput {
                policy: &policy,
                observation: &partial_obs,
                plan: &plan,
                revocation_receipt_ref: REF_EVIDENCE,
                observed_revocation_ms: 12,
                mutated_bpf_loader_state: false,
            }
        ),
        Err(molten_world_replay::forensic_capsule::ForensicCapsuleError::IncompleteObservationWindow)
    );

    // 4. BPF loader mutation denies with BpfLoaderMutationDetected!
    assert_eq!(
        molten_world_replay::forensic_capsule::seal_redacted_forensic_capsule(
            &molten_world_replay::forensic_capsule::ForensicCapsuleSealInput {
                policy: &policy,
                observation: &attack,
                plan: &plan,
                revocation_receipt_ref: REF_EVIDENCE,
                observed_revocation_ms: 12,
                mutated_bpf_loader_state: true,
            }
        ),
        Err(molten_world_replay::forensic_capsule::ForensicCapsuleError::BpfLoaderMutationDetected)
    );

    // 5. Revocation latency > 100 ms denies with RevocationSloExceeded!
    assert_eq!(
        molten_world_replay::forensic_capsule::seal_redacted_forensic_capsule(
            &molten_world_replay::forensic_capsule::ForensicCapsuleSealInput {
                policy: &policy,
                observation: &attack,
                plan: &plan,
                revocation_receipt_ref: REF_EVIDENCE,
                observed_revocation_ms: 101,
                mutated_bpf_loader_state: false,
            }
        ),
        Err(molten_world_replay::forensic_capsule::ForensicCapsuleError::RevocationSloExceeded {
            observed_ms: 101,
            limit_ms: 100,
        })
    );
    Ok(())
}

// r[verify linux_ebpf_observability.protected_rescue_allowlist]
#[hegel::test(test_cases = 32)]
fn hegel_all_7_verified_protected_rescue_units_are_never_quarantined_or_captured(tc: hegel::TestCase) {
    let policy_res = sample_policy();
    assert!(policy_res.is_ok(), "sample policy failed: {policy_res:?}");
    let Ok(policy) = policy_res else {
        return;
    };
    let rescue_idx = tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(6));
    let tty_num = tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(9));

    let entry = molten_service_fsm_core::auto_containment::PROTECTED_RESCUE_ALLOWLIST[rescue_idx];
    let unit_name = match entry.unit_match {
        molten_service_fsm_core::auto_containment::ProtectedUnitMatch::Exact(name) => name.to_owned(),
        molten_service_fsm_core::auto_containment::ProtectedUnitMatch::Prefix(prefix) => {
            format!("{prefix}{tty_num}.service")
        }
    };
    let cgroup_path = if entry.cgroup_prefix.ends_with(".service") {
        entry.cgroup_prefix.to_owned()
    } else {
        format!("{}/{unit_name}", entry.cgroup_prefix)
    };
    let exec_path = format!(
        "/nix/store/0123456789abcdef0123456789abcdef-{}{}",
        entry.rescue_id, entry.required_store_binary_suffix
    );

    let obs = molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
        window_ref: REF_WINDOW.to_owned(),
        window_status: molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus::Complete,
        observed_at_tick: 100,
        unit_name,
        cgroup_path,
        spoofable_comm: String::from("adversarial-comm"),
        executable_path: exec_path,
        expected_binary_digest_ref: Some(REF_RESCUE_BIN.to_owned()),
        observed_binary_digest_ref: Some(REF_RESCUE_BIN.to_owned()),
        is_anomaly_flagged: true,
        active_lease_refs: vec![String::from("rescue-cap")],
        active_session_refs: Vec::new(),
        active_stream_refs: Vec::new(),
        active_assertion_refs: Vec::new(),
    };

    let decision =
        molten_service_fsm_core::auto_containment::evaluate_ebpf_containment(&policy, Some(&valid_grant()), &obs, 100)
            .expect("eval");
    assert!(matches!(
        decision,
        molten_service_fsm_core::auto_containment::ContainmentDecision::ProtectedRescueExempt { rescue_id, .. } if rescue_id == entry.rescue_id
    ));

    // Even if a forged plan were passed directly to seal_redacted_forensic_capsule, the verified
    // digest-pinned match still denies fail-closed!
    let dummy_attack = molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
        unit_name: String::from("other.service"),
        cgroup_path: String::from("system.slice/other.service"),
        executable_path: String::from("/tmp/other"),
        observed_binary_digest_ref: Some(REF_TAMPERED_BIN.to_owned()),
        ..obs.clone()
    };
    let forged_plan_res = evaluate_plan(&policy, &dummy_attack);
    assert!(forged_plan_res.is_ok(), "evaluate_plan failed: {forged_plan_res:?}");
    let Ok(forged_plan) = forged_plan_res else {
        return;
    };
    assert_eq!(
        molten_world_replay::forensic_capsule::seal_redacted_forensic_capsule(
            &molten_world_replay::forensic_capsule::ForensicCapsuleSealInput {
                policy: &policy,
                observation: &obs,
                plan: &forged_plan,
                revocation_receipt_ref: REF_EVIDENCE,
                observed_revocation_ms: 5,
                mutated_bpf_loader_state: false,
            }
        ),
        Err(molten_world_replay::forensic_capsule::ForensicCapsuleError::ProtectedRescueTargetForbidden {
            rescue_id: entry.rescue_id,
        })
    );
}

// r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
#[hegel::test(test_cases = 32)]
fn hegel_sealed_forensic_capsules_never_leak_secrets_and_roundtrip_deterministically(tc: hegel::TestCase) {
    let policy_res = sample_policy();
    assert!(policy_res.is_ok(), "sample policy failed: {policy_res:?}");
    let Ok(policy) = policy_res else {
        return;
    };
    let suffix = tc.draw(hegel::generators::integers::<u32>().min_value(1).max_value(99_999));
    let latency_ms = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(100));
    let is_tampered = tc.draw(hegel::generators::booleans());

    let obs = molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
        window_ref: REF_WINDOW.to_owned(),
        window_status: molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus::Complete,
        observed_at_tick: 100,
        unit_name: format!("app-worker-{suffix}.service"),
        cgroup_path: format!("system.slice/app-worker-{suffix}.service"),
        spoofable_comm: String::from("password=DO_NOT_LEAK"),
        executable_path: if is_tampered {
            String::from("/nix/store/0123456789abcdef0123456789abcdef-app/bin/app")
        } else {
            String::from("/tmp/rogue --secret=DO_NOT_LEAK")
        },
        expected_binary_digest_ref: Some(REF_EXPECTED_BIN.to_owned()),
        observed_binary_digest_ref: Some(if is_tampered {
            REF_TAMPERED_BIN.to_owned()
        } else {
            REF_EXPECTED_BIN.to_owned()
        }),
        is_anomaly_flagged: true,
        active_lease_refs: vec![String::from("cap-1")],
        active_session_refs: Vec::new(),
        active_stream_refs: Vec::new(),
        active_assertion_refs: Vec::new(),
    };
    let plan_res = evaluate_plan(&policy, &obs);
    assert!(plan_res.is_ok(), "evaluate_plan failed: {plan_res:?}");
    let Ok(plan) = plan_res else {
        return;
    };

    let input = molten_world_replay::forensic_capsule::ForensicCapsuleSealInput {
        policy: &policy,
        observation: &obs,
        plan: &plan,
        revocation_receipt_ref: REF_EVIDENCE,
        observed_revocation_ms: latency_ms,
        mutated_bpf_loader_state: false,
    };
    let sealed_a = molten_world_replay::forensic_capsule::seal_redacted_forensic_capsule(&input)
        .expect("valid forensic request seals");
    let sealed_b =
        molten_world_replay::forensic_capsule::seal_redacted_forensic_capsule(&input).expect("deterministic re-seal");
    assert_eq!(sealed_a.capsule_ref, sealed_b.capsule_ref);
    assert_eq!(sealed_a.canonical_bytes, sealed_b.canonical_bytes);
    assert!(!sealed_a.contains_raw_secrets_or_cmdline);
    assert!(!format!("{sealed_a:?}").contains("DO_NOT_LEAK"));

    let parsed = molten_preserves_shell::parse_canonical_bytes(&sealed_a.canonical_bytes).expect("parse bytes");
    let verified =
        molten_world_replay::forensic_capsule::verify_forensic_capsule_value(&parsed).expect("verify parsed capsule");
    assert_eq!(verified.capsule_ref, sealed_a.capsule_ref);
}

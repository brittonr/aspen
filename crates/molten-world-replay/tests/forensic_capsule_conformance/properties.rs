fn build_rescue_observation(
    entry: &molten_service_fsm_core::auto_containment::ProtectedRescueEntry,
    tty_num: u8,
) -> molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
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
    assert!(!unit_name.is_empty());
    assert!(exec_path.starts_with("/nix/store/"));
    molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
        window_ref: crate::helpers::REF_WINDOW.to_owned(),
        window_status: molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus::Complete,
        observed_at_tick: 100,
        unit_name,
        cgroup_path,
        spoofable_comm: String::from("adversarial-comm"),
        executable_path: exec_path,
        expected_binary_digest_ref: Some(crate::helpers::REF_RESCUE_BIN.to_owned()),
        observed_binary_digest_ref: Some(crate::helpers::REF_RESCUE_BIN.to_owned()),
        is_anomaly_flagged: true,
        active_lease_refs: vec![String::from("rescue-cap")],
        active_session_refs: Vec::new(),
        active_stream_refs: Vec::new(),
        active_assertion_refs: Vec::new(),
    }
}

// r[verify linux_ebpf_observability.protected_rescue_allowlist]
#[hegel::test(test_cases = 32)]
fn hegel_all_7_verified_protected_rescue_units_are_never_quarantined_or_captured(tc: hegel::TestCase) {
    let policy_res = crate::helpers::sample_policy();
    assert!(policy_res.is_ok(), "sample policy failed: {policy_res:?}");
    let Ok(policy) = policy_res else {
        return;
    };
    let rescue_idx = tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(6));
    let tty_num = tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(9));
    let entry = molten_service_fsm_core::auto_containment::PROTECTED_RESCUE_ALLOWLIST[rescue_idx];
    let obs = build_rescue_observation(&entry, tty_num);

    let decision = molten_service_fsm_core::auto_containment::evaluate_ebpf_containment(
        &policy,
        Some(&crate::helpers::valid_grant()),
        &obs,
        100,
    )
    .expect("eval");
    assert!(matches!(
        decision,
        molten_service_fsm_core::auto_containment::ContainmentDecision::ProtectedRescueExempt { rescue_id, .. } if rescue_id == entry.rescue_id
    ));

    let dummy_attack = molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
        unit_name: String::from("other.service"),
        cgroup_path: String::from("system.slice/other.service"),
        executable_path: String::from("/tmp/other"),
        observed_binary_digest_ref: Some(crate::helpers::REF_TAMPERED_BIN.to_owned()),
        ..obs.clone()
    };
    let forged_plan_res = crate::helpers::evaluate_plan(&policy, &dummy_attack);
    assert!(forged_plan_res.is_ok(), "evaluate_plan failed: {forged_plan_res:?}");
    let Ok(forged_plan) = forged_plan_res else {
        return;
    };
    assert_eq!(
        crate::helpers::seal_default(&policy, &obs, &forged_plan, 5),
        Err(molten_world_replay::forensic_capsule::EvidenceBundleError::ProtectedRescueTargetForbidden {
            rescue_id: entry.rescue_id,
        })
    );
}

// r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
#[hegel::test(test_cases = 32)]
fn hegel_sealed_forensic_capsules_never_leak_secrets_and_roundtrip_deterministically(tc: hegel::TestCase) {
    let policy_res = crate::helpers::sample_policy();
    assert!(policy_res.is_ok(), "sample policy failed: {policy_res:?}");
    let Ok(policy) = policy_res else {
        return;
    };
    let suffix = tc.draw(hegel::generators::integers::<u32>().min_value(1).max_value(99_999));
    let latency_ms = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(100));
    let is_tampered = tc.draw(hegel::generators::booleans());

    let obs = molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
        window_ref: crate::helpers::REF_WINDOW.to_owned(),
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
        expected_binary_digest_ref: Some(crate::helpers::REF_EXPECTED_BIN.to_owned()),
        observed_binary_digest_ref: Some(if is_tampered {
            crate::helpers::REF_TAMPERED_BIN.to_owned()
        } else {
            crate::helpers::REF_EXPECTED_BIN.to_owned()
        }),
        is_anomaly_flagged: true,
        active_lease_refs: vec![String::from("cap-1")],
        active_session_refs: Vec::new(),
        active_stream_refs: Vec::new(),
        active_assertion_refs: Vec::new(),
    };
    let plan_res = crate::helpers::evaluate_plan(&policy, &obs);
    assert!(plan_res.is_ok(), "evaluate_plan failed: {plan_res:?}");
    let Ok(plan) = plan_res else {
        return;
    };

    let sealed_a =
        crate::helpers::seal_default(&policy, &obs, &plan, latency_ms).expect("valid forensic request seals");
    let sealed_b = crate::helpers::seal_default(&policy, &obs, &plan, latency_ms).expect("deterministic re-seal");
    assert_eq!(sealed_a.capsule_ref, sealed_b.capsule_ref);
    assert_eq!(sealed_a.canonical_bytes, sealed_b.canonical_bytes);
    assert!(!sealed_a.contains_raw_secrets_or_cmdline);
    assert!(!format!("{sealed_a:?}").contains("DO_NOT_LEAK"));

    let parsed = molten_preserves_shell::parse_canonical_bytes(&sealed_a.canonical_bytes).expect("parse bytes");
    let verified =
        molten_world_replay::forensic_capsule::check_evidence_bundle_value(&parsed).expect("verify parsed capsule");
    assert_eq!(verified.capsule_ref, sealed_a.capsule_ref);
}

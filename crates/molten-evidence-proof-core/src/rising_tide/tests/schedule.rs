use super::*;

#[test]
fn schedule_evaluation_honestly_skips_kvm_on_non_kvm_hosts_and_claims_with_fence() {
    let schedules = alloc::vec![
        RisingTideSchedule {
            schema: alloc::string::String::from(RISING_TIDE_SCHEDULE_SCHEMA),
            schedule_id: alloc::string::String::from("chaos-vm-hourly"),
            profile: alloc::string::String::from("chaoscontrol-vm-tier1"),
            required_verify_kvm: true,
            required_arch: Some(alloc::string::String::from("x86_64-linux")),
            interval_secs: 3600,
            generation_fence: 1,
            next_due_unix_secs: 1000,
            last_claimed_by: None,
            last_receipt_blake3: None,
        },
        RisingTideSchedule {
            schema: alloc::string::String::from(RISING_TIDE_SCHEDULE_SCHEMA),
            schedule_id: alloc::string::String::from("cross-host-live"),
            profile: alloc::string::String::from("aspen-mesh-live"),
            required_verify_kvm: false,
            required_arch: None,
            interval_secs: 1800,
            generation_fence: 1,
            next_due_unix_secs: 1000,
            last_claimed_by: None,
            last_receipt_blake3: None,
        },
        RisingTideSchedule {
            schema: alloc::string::String::from(RISING_TIDE_SCHEDULE_SCHEMA),
            schedule_id: alloc::string::String::from("future-check"),
            profile: alloc::string::String::from("future"),
            required_verify_kvm: false,
            required_arch: None,
            interval_secs: 600,
            generation_fence: 1,
            next_due_unix_secs: 2000,
            last_claimed_by: None,
            last_receipt_blake3: None,
        },
    ];

    // Non-KVM macOS/aarch64 host honestly skips KVM schedule and only claims non-KVM due work.
    let mac_host = HostCapabilityProfile {
        host: alloc::string::String::from("britton-mac-pro"),
        arch: alloc::string::String::from("aarch64-darwin"),
        verify_kvm: false,
        dev_kvm_present: false,
        lan_ip: Some(alloc::string::String::from("192.168.1.50")),
        generation_blake3: None,
    };
    let mac_eval = evaluate_due_schedules(&schedules, &mac_host, 1200);
    assert_eq!(mac_eval.due.len(), 1);
    assert_eq!(mac_eval.due[0].schedule_id, "cross-host-live");
    assert_eq!(mac_eval.skipped.len(), 2);
    assert_eq!(mac_eval.skipped[0].schedule_id, "chaos-vm-hourly");
    assert_eq!(mac_eval.skipped[0].reason, ScheduleSkipReason::VerifyKvmDisabled);
    assert_eq!(mac_eval.skipped[1].schedule_id, "future-check");
    assert_eq!(mac_eval.skipped[1].reason, ScheduleSkipReason::NotYetDue);

    // KVM-enabled x86_64 host without /dev/kvm skips KVM honestly with DevKvmAbsent.
    let no_dev_kvm = HostCapabilityProfile {
        host: alloc::string::String::from("aspen-no-dev"),
        arch: alloc::string::String::from("x86_64-linux"),
        verify_kvm: true,
        dev_kvm_present: false,
        lan_ip: None,
        generation_blake3: None,
    };
    let no_dev_eval = evaluate_due_schedules(&schedules, &no_dev_kvm, 1200);
    assert!(
        no_dev_eval
            .skipped
            .iter()
            .any(|s| s.schedule_id == "chaos-vm-hourly" && s.reason == ScheduleSkipReason::DevKvmAbsent)
    );

    // Full KVM x86_64 host gets both due schedules and bumps generation_fence on claim.
    let kvm_host = HostCapabilityProfile {
        host: alloc::string::String::from("britton-desktop"),
        arch: alloc::string::String::from("x86_64-linux"),
        verify_kvm: true,
        dev_kvm_present: true,
        lan_ip: Some(alloc::string::String::from("192.168.1.10")),
        generation_blake3: Some(test_gen_hex("desktop-gen")),
    };
    let kvm_eval = evaluate_due_schedules(&schedules, &kvm_host, 1200);
    assert_eq!(kvm_eval.due.len(), 2);
    let claimed = claim_schedule_window(&kvm_eval.due[0], &kvm_host, 1200).expect("claim due schedule");
    assert_eq!(claimed.generation_fence, 2);
    assert_eq!(claimed.next_due_unix_secs, 1200 + 3600);
    assert_eq!(claimed.last_claimed_by.as_deref(), Some("britton-desktop"));

    // Re-claiming the same window immediately fails because next_due_unix_secs advanced.
    assert!(matches!(
        claim_schedule_window(&claimed, &kvm_host, 1200),
        Err(RisingTideError::ScheduleNotDue { .. })
    ));
}

#[test]
fn schedule_evaluation_checks_arch_mismatch_and_invalid_interval() {
    let schedules = alloc::vec![
        RisingTideSchedule {
            schema: alloc::string::String::from(RISING_TIDE_SCHEDULE_SCHEMA),
            schedule_id: alloc::string::String::from("arm-only"),
            profile: alloc::string::String::from("darwin-check"),
            required_verify_kvm: false,
            required_arch: Some(alloc::string::String::from("aarch64-darwin")),
            interval_secs: 300,
            generation_fence: 1,
            next_due_unix_secs: 100,
            last_claimed_by: None,
            last_receipt_blake3: None,
        },
        RisingTideSchedule {
            schema: alloc::string::String::from(RISING_TIDE_SCHEDULE_SCHEMA),
            schedule_id: alloc::string::String::from("bad-zero-interval"),
            profile: alloc::string::String::from("broken"),
            required_verify_kvm: false,
            required_arch: None,
            interval_secs: 0,
            generation_fence: 1,
            next_due_unix_secs: 100,
            last_claimed_by: None,
            last_receipt_blake3: None,
        },
    ];

    let x86_host = HostCapabilityProfile {
        host: alloc::string::String::from("aspen1"),
        arch: alloc::string::String::from("x86_64-linux"),
        verify_kvm: true,
        dev_kvm_present: true,
        lan_ip: None,
        generation_blake3: None,
    };

    let eval = evaluate_due_schedules(&schedules, &x86_host, 500);
    assert!(eval.due.is_empty());
    assert_eq!(eval.skipped.len(), 2);
    assert_eq!(eval.skipped[0].schedule_id, "arm-only");
    assert_eq!(eval.skipped[0].reason, ScheduleSkipReason::ArchMismatch);
    assert_eq!(eval.skipped[1].schedule_id, "bad-zero-interval");
    assert_eq!(eval.skipped[1].reason, ScheduleSkipReason::InvalidSchedule);
}

#[test]
fn rising_tide_schedule_bridges_cleanly_to_durable_schedule_v1_and_enforces_capabilities() {
    let receipt_digest = test_gen_hex("rt-last-receipt");
    let rt = RisingTideSchedule {
        schema: alloc::string::String::from(RISING_TIDE_SCHEDULE_SCHEMA),
        schedule_id: alloc::string::String::from("rt-chaos-kvm"),
        profile: alloc::string::String::from("chaoscontrol-vm-matrix"),
        required_verify_kvm: true,
        required_arch: Some(alloc::string::String::from("x86_64")),
        interval_secs: 3600,
        generation_fence: 7,
        next_due_unix_secs: 10_000,
        last_claimed_by: Some(alloc::string::String::from("aspen2")),
        last_receipt_blake3: Some(receipt_digest.clone()),
    };

    // Zero lease TTL must be rejected fail-closed.
    assert!(matches!(
        rt.to_durable_schedule_v1(0, RisingTideCatchUpPolicy::RunLatestOnce, 3),
        Err(RisingTideError::InvalidSchedule(_))
    ));

    let durable = rt
        .to_durable_schedule_v1(600, RisingTideCatchUpPolicy::RunLatestOnce, 3)
        .expect("bridge to DurableScheduleV1");
    assert_eq!(durable.schema, RISING_TIDE_DURABLE_SCHEDULE_SCHEMA);
    assert_eq!(durable.fence_term, 3);
    assert_eq!(durable.fence_index, 7);
    assert!(durable.required_capabilities.contains("verify_kvm"));
    assert!(durable.required_capabilities.contains("arch:x86_64"));

    // Round-trip back to RisingTideSchedule is lossless.
    let roundtripped = RisingTideSchedule::from_durable_schedule_v1(&durable).expect("roundtrip back");
    assert_eq!(roundtripped, rt);

    // Host capability gating works through DurableScheduleV1::host_is_eligible.
    let non_kvm_host = HostCapabilityProfile {
        host: alloc::string::String::from("aspen3"),
        arch: alloc::string::String::from("x86_64"),
        verify_kvm: false,
        dev_kvm_present: false,
        lan_ip: None,
        generation_blake3: None,
    };
    assert_eq!(
        durable.host_is_eligible(&non_kvm_host, 10_000),
        Err(RisingTideError::ScheduleNotEligible {
            schedule_id: alloc::string::String::from("rt-chaos-kvm"),
            reason: ScheduleSkipReason::VerifyKvmDisabled,
        })
    );

    let kvm_host = HostCapabilityProfile {
        host: alloc::string::String::from("aspen2"),
        arch: alloc::string::String::from("x86_64"),
        verify_kvm: true,
        dev_kvm_present: true,
        lan_ip: None,
        generation_blake3: None,
    };
    assert!(durable.host_is_eligible(&kvm_host, 10_000).is_ok());
    assert!(matches!(durable.host_is_eligible(&kvm_host, 9_999), Err(RisingTideError::ScheduleNotDue { .. })));

    // B7: Unknown or misspelled capability strings MUST fail closed (never silently dropped).
    let mut unknown_cap = durable.clone();
    unknown_cap.required_capabilities.insert(alloc::string::String::from("gpu:h100"));
    assert!(matches!(
        RisingTideSchedule::from_durable_schedule_v1(&unknown_cap),
        Err(RisingTideError::InvalidSchedule(_))
    ));
    assert!(matches!(unknown_cap.host_is_eligible(&kvm_host, 10_000), Err(RisingTideError::InvalidSchedule(_))));

    let mut misspelled = durable;
    misspelled.required_capabilities.remove("verify_kvm");
    misspelled.required_capabilities.insert(alloc::string::String::from("verify-kvm"));
    assert!(matches!(misspelled.host_is_eligible(&kvm_host, 10_000), Err(RisingTideError::InvalidSchedule(_))));
}

use super::testsupport::*;
use super::*;

// r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
#[test]
fn enforcer_quarantines_non_store_execve_revokes_capabilities_and_pins_redacted_capsule() {
    let policy = sample_policy();
    let auth = valid_authority();
    let mut shell = AutoContainmentEnforcer::new(
        SpyQuarantinePort::default(),
        SpyRevocationPort {
            broadcasts: 0,
            propagation_ms: 18,
        },
        SpyForensicStore::default(),
    );

    let obs = molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
        window_ref: WINDOW_REF.to_owned(),
        window_status: molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus::Complete,
        observed_at_tick: 100,
        unit_name: "compromised-worker.service".to_owned(),
        cgroup_path: "system.slice/compromised-worker.service".to_owned(),
        spoofable_comm: "secret=SUPERSECRET_DO_NOT_LEAK".to_owned(),
        executable_path: "/dev/shm/payload --token=LEAK_ME".to_owned(),
        expected_binary_digest_ref: Some(APP_DIGEST.to_owned()),
        observed_binary_digest_ref: Some(TAMPERED_DIGEST.to_owned()),
        is_anomaly_flagged: true,
        active_lease_refs: vec!["lease-a".to_owned(), "lease-b".to_owned()],
        active_session_refs: vec!["unix-sess-1".to_owned()],
        active_stream_refs: vec!["iroh-stream-1".to_owned()],
        active_assertion_refs: vec!["ds-assert-1".to_owned()],
    };

    let report = shell.process_observation(&policy, Some(&auth), &obs, 100).expect("quarantine executes");
    match report {
        ContainmentExecutionReport::QuarantinedAndCaptured(captured) => {
            let QuarantinedAndCapturedReport {
                revocation_receipt,
                capsule,
                retention_hold,
                ..
            } = *captured;
            assert_eq!(revocation_receipt.revoked_lease_count, 2);
            assert_eq!(revocation_receipt.fenced_stream_count, 1);
            assert_eq!(revocation_receipt.retracted_assertion_count, 1);
            assert!(revocation_receipt.observed_propagation_ms <= 100);
            assert!(retention_hold.is_pinned);
            assert!(!capsule.contains_raw_secrets_or_cmdline);
            // Confidentiality guarantee: capsule debug/fields contain ZERO secret/cmdline bytes!
            let rendered = format!("{capsule:?}");
            assert!(!rendered.contains("SUPERSECRET_DO_NOT_LEAK"));
            assert!(!rendered.contains("LEAK_ME"));
            assert!(!rendered.contains("/dev/shm/payload"));
        }
        other => panic!("expected QuarantinedAndCaptured, got {other:?}"),
    }
    assert_eq!(shell.quarantine_port().quarantined_units, vec!["compromised-worker.service"]);
    assert_eq!(shell.revocation_port().broadcasts, 1);
    assert_eq!(shell.forensic_port().pinned_capsules.len(), 1);
}

// r[verify linux_ebpf_observability.protected_rescue_allowlist]
#[test]
fn enforcer_never_quarantines_or_revokes_verified_rescue_or_console_or_break_glass_units() {
    let policy = sample_policy();
    let auth = valid_authority();
    let mut shell = AutoContainmentEnforcer::new(
        SpyQuarantinePort::default(),
        SpyRevocationPort {
            broadcasts: 0,
            propagation_ms: 10,
        },
        SpyForensicStore::default(),
    );

    let protected_cases = [
        (
            "onixos-rescue-iroh.service",
            "system.slice/onixos-rescue-iroh.service",
            "/nix/store/0123456789abcdef0123456789abcdef-onixos-rescue-iroh/bin/onixos-rescue-iroh",
        ),
        (
            "serial-getty@ttyS0.service",
            "system.slice/system-serial\\x2dgetty.slice/serial-getty@ttyS0.service",
            "/nix/store/0123456789abcdef0123456789abcdef-local-serial-getty/sbin/agetty",
        ),
        (
            "getty@tty1.service",
            "system.slice/system-getty.slice/getty@tty1.service",
            "/nix/store/0123456789abcdef0123456789abcdef-local-tty-getty/sbin/agetty",
        ),
        (
            "aspen-break-glass-recovery.service",
            "system.slice/aspen-break-glass-recovery.service",
            "/nix/store/0123456789abcdef0123456789abcdef-aspen-break-glass-recovery/bin/aspen-break-glass-recovery",
        ),
    ];

    for (unit, cgroup, path) in protected_cases {
        let obs = molten_service_fsm_core::auto_containment::EbpfContainmentObservation {
            window_ref: WINDOW_REF.to_owned(),
            window_status: molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus::Complete,
            observed_at_tick: 120,
            unit_name: unit.to_owned(),
            cgroup_path: cgroup.to_owned(),
            spoofable_comm: unit.to_owned(),
            executable_path: path.to_owned(),
            expected_binary_digest_ref: Some(RESCUE_DIGEST.to_owned()),
            observed_binary_digest_ref: Some(RESCUE_DIGEST.to_owned()),
            is_anomaly_flagged: true,
            active_lease_refs: vec!["rescue-cap".to_owned()],
            active_session_refs: vec!["rescue-sess".to_owned()],
            active_stream_refs: vec!["rescue-stream".to_owned()],
            active_assertion_refs: vec!["rescue-assert".to_owned()],
        };
        let report = shell
            .process_observation(&policy, Some(&auth), &obs, 120)
            .expect("protected rescue evaluates cleanly");
        assert!(matches!(report, ContainmentExecutionReport::ProtectedRescueExempt {
            quarantine_executed: false,
            ..
        }));
    }

    // ZERO quarantine calls and ZERO revocation broadcasts executed against protected rescue!
    assert!(shell.quarantine_port().quarantined_units.is_empty());
    assert_eq!(shell.revocation_port().broadcasts, 0);
}

// r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
// r[verify linux_ebpf_observability.protected_rescue_allowlist]
#[test]
fn enforcer_rejects_bpf_loader_mutation_missing_authority_and_adversarial_policy_removal() {
    let policy = sample_policy();
    let auth = valid_authority();
    let obs = spoofed_worker_observation();

    // 1. Missing authority -> AuditOnly, zero quarantine calls.
    let mut unauth_shell = AutoContainmentEnforcer::new(
        SpyQuarantinePort::default(),
        SpyRevocationPort {
            broadcasts: 0,
            propagation_ms: 12,
        },
        SpyForensicStore::default(),
    );
    let unauth_report = unauth_shell.process_observation(&policy, None, &obs, 150).expect("audit only succeeds");
    assert!(matches!(unauth_report, ContainmentExecutionReport::AuditOnly {
        reason: molten_service_fsm_core::auto_containment::ContainmentAuditReason::MissingContainmentAuthority,
        quarantine_executed: false,
        ..
    }));
    assert!(unauth_shell.quarantine_port().quarantined_units.is_empty());

    // 2. Quarantine port claiming BPF loader mutation MUST fail closed!
    let mut bpf_mutating_shell = AutoContainmentEnforcer::new(
        SpyQuarantinePort {
            quarantined_units: Vec::new(),
            mutate_bpf_loader: true,
        },
        SpyRevocationPort {
            broadcasts: 0,
            propagation_ms: 12,
        },
        SpyForensicStore::default(),
    );
    let bpf_err = bpf_mutating_shell
        .process_observation(&policy, Some(&auth), &obs, 150)
        .expect_err("BPF loader mutation must fail closed");
    assert!(bpf_err.contains("read-only eBPF boundary"), "unexpected error: {bpf_err}");

    // 3. Adversarial policy reload trying to remove serial-getty@ or wildcard `*` MUST deny!
    let adversarial = molten_service_fsm_core::auto_containment::AutoContainmentPolicyUpdate {
        policy_ref: POLICY_REF.to_owned(),
        policy_authority_ref: AUTH_REF.to_owned(),
        is_enabled: true,
        is_override_builtin_rescue_requested: false,
        requested_allowlist_removals: vec!["*".to_owned()],
        pinned_rescue_digests: policy.pinned_rescue_digests().to_vec(),
        allow_mantle_store_prefix: true,
        revocation_slo_ms: 100,
    };
    assert_eq!(
        molten_service_fsm_core::auto_containment::validate_auto_containment_policy_update(&adversarial),
        Err(molten_service_fsm_core::auto_containment::ContainmentPolicyError::ProtectedRescueInvariantViolation)
    );
}

use super::*;

const POLICY_REF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
const AUTH_REF: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
const WINDOW_REF: &str = "blake3:3333333333333333333333333333333333333333333333333333333333333333";
const RESCUE_DIGEST: &str = "blake3:4444444444444444444444444444444444444444444444444444444444444444";
const APP_DIGEST: &str = "blake3:5555555555555555555555555555555555555555555555555555555555555555";
const TAMPERED_DIGEST: &str = "blake3:6666666666666666666666666666666666666666666666666666666666666666";

fn sample_pinned_digests() -> Vec<PinnedRescueBinaryDigest> {
    PROTECTED_RESCUE_ALLOWLIST
        .iter()
        .map(|entry| PinnedRescueBinaryDigest {
            rescue_id: entry.rescue_id.to_string(),
            immutable_store_path: format!(
                "/nix/store/0123456789abcdef0123456789abcdef-{}{}",
                entry.rescue_id, entry.required_store_binary_suffix
            ),
            binary_digest_ref: RESCUE_DIGEST.to_string(),
        })
        .collect()
}

fn admitted_policy() -> AdmittedAutoContainmentPolicy {
    validate_auto_containment_policy_update(&AutoContainmentPolicyUpdate {
        policy_ref: POLICY_REF.to_string(),
        policy_authority_ref: AUTH_REF.to_string(),
        is_enabled: true,
        is_override_builtin_rescue_requested: false,
        requested_allowlist_removals: Vec::new(),
        pinned_rescue_digests: sample_pinned_digests(),
        allow_mantle_store_prefix: true,
        revocation_slo_ms: 100,
    })
    .expect("valid policy update admits")
}

fn valid_authority() -> ContainmentAuthorityGrant {
    ContainmentAuthorityGrant {
        authority_ref: AUTH_REF.to_string(),
        is_explicit_containment_authority: true,
        forbids_bpf_loader_mutation: true,
        granted_at_tick: 100,
        expires_at_tick: 1_000,
    }
}

fn genuine_rescue_observation() -> EbpfContainmentObservation {
    EbpfContainmentObservation {
        window_ref: WINDOW_REF.to_string(),
        window_status: EbpfObservationWindowStatus::Complete,
        observed_at_tick: 200,
        unit_name: "onixos-rescue-iroh.service".to_string(),
        cgroup_path: "system.slice/onixos-rescue-iroh.service".to_string(),
        spoofable_comm: "onixos-rescue-iroh".to_string(),
        executable_path: "/nix/store/0123456789abcdef0123456789abcdef-onixos-rescue-iroh/bin/onixos-rescue-iroh"
            .to_string(),
        expected_binary_digest_ref: Some(RESCUE_DIGEST.to_string()),
        observed_binary_digest_ref: Some(RESCUE_DIGEST.to_string()),
        is_anomaly_flagged: true,
        active_lease_refs: vec!["rescue-lease".to_string()],
        active_session_refs: Vec::new(),
        active_stream_refs: Vec::new(),
        active_assertion_refs: Vec::new(),
    }
}

// r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
#[test]
fn non_store_execve_and_tampered_digest_emit_quarantine_plan_while_partial_or_unauth_audit_only() {
    let policy = admitted_policy();
    let auth = valid_authority();

    let non_store = EbpfContainmentObservation {
        window_ref: WINDOW_REF.to_string(),
        window_status: EbpfObservationWindowStatus::Complete,
        observed_at_tick: 200,
        unit_name: "demo-worker.service".to_string(),
        cgroup_path: "system.slice/demo-worker.service".to_string(),
        spoofable_comm: "demo-worker".to_string(),
        executable_path: "/tmp/dropper".to_string(),
        expected_binary_digest_ref: Some(APP_DIGEST.to_string()),
        observed_binary_digest_ref: Some(TAMPERED_DIGEST.to_string()),
        is_anomaly_flagged: true,
        active_lease_refs: vec!["lease-1".to_string()],
        active_session_refs: vec!["sess-1".to_string()],
        active_stream_refs: vec!["stream-1".to_string()],
        active_assertion_refs: vec!["assert-1".to_string()],
    };
    let decision = evaluate_ebpf_containment(&policy, Some(&auth), &non_store, 200).expect("eval");
    match decision {
        ContainmentDecision::QuarantineAndRevoke(plan) => {
            assert_eq!(plan.trigger_kind, EbpfContainmentTriggerKind::NonStoreExecve);
            assert!(plan.requires_replay_complete_capsule);
            assert!(plan.forbids_bpf_loader_mutation);
            assert!(plan.revocation_slo_ms <= 100);
        }
        other => panic!("expected QuarantineAndRevoke, got {other:?}"),
    }

    // Path traversal `/nix/store/../tmp/evil` MUST still classify as NonStoreExecve!
    let mut traversal = non_store.clone();
    traversal.executable_path = "/nix/store/abc/../tmp/evil".to_string();
    assert!(matches!(
        evaluate_ebpf_containment(&policy, Some(&auth), &traversal, 200).expect("eval"),
        ContainmentDecision::QuarantineAndRevoke(_)
    ));

    // Missing ContainmentAuthority MUST NOT quarantine (audit-only).
    assert_eq!(
        evaluate_ebpf_containment(&policy, None, &non_store, 200).expect("eval"),
        ContainmentDecision::AuditOnlyDenial {
            reason: ContainmentAuditReason::MissingContainmentAuthority,
            trigger_kind: Some(EbpfContainmentTriggerKind::NonStoreExecve),
        }
    );

    // Partial/lossy eBPF window MUST NOT quarantine (audit-only).
    let mut partial = non_store;
    partial.window_status = EbpfObservationWindowStatus::PartialLossy;
    assert_eq!(
        evaluate_ebpf_containment(&policy, Some(&auth), &partial, 200).expect("eval"),
        ContainmentDecision::AuditOnlyDenial {
            reason: ContainmentAuditReason::PartialOrCorruptWindow,
            trigger_kind: None,
        }
    );
}

// r[verify linux_ebpf_observability.protected_rescue_allowlist]
#[test]
fn protected_rescue_exempts_verified_store_digest_and_rejects_spoofed_comm_or_policy_strip() {
    let policy = admitted_policy();
    let auth = valid_authority();

    // 1. Genuine verified onixos-rescue-iroh at immutable /nix/store path + matching digest -> EXEMPT.
    let genuine_rescue = genuine_rescue_observation();
    assert_eq!(
        evaluate_ebpf_containment(&policy, Some(&auth), &genuine_rescue, 200).expect("eval"),
        ContainmentDecision::ProtectedRescueExempt {
            rescue_id: "onixos-rescue-iroh",
            critical_alert_code: "protected-rescue-exempt-onixos-rescue-iroh",
            allow_readonly_forensic_capture: true,
        }
    );

    // 2. Spoofed attacker using PR_SET_NAME comm="onixos-rescue-iroh" + /tmp/onixos-rescue-iroh ->
    //    QUARANTINED!
    let mut spoofed = genuine_rescue.clone();
    spoofed.executable_path = "/tmp/onixos-rescue-iroh".to_string();
    assert!(matches!(
        evaluate_ebpf_containment(&policy, Some(&auth), &spoofed, 200).expect("eval"),
        ContainmentDecision::QuarantineAndRevoke(_)
    ));

    // 3. Tampered digest inside rescue unit -> NOT exempt, QUARANTINED!
    let mut tampered_rescue = genuine_rescue;
    tampered_rescue.observed_binary_digest_ref = Some(TAMPERED_DIGEST.to_string());
    assert!(matches!(
        evaluate_ebpf_containment(&policy, Some(&auth), &tampered_rescue, 200).expect("eval"),
        ContainmentDecision::QuarantineAndRevoke(_)
    ));

    // 4. Policy update attempting to strip onixos-rescue-iroh or override builtin allowlist -> DENY!
    let strip_attempt = AutoContainmentPolicyUpdate {
        policy_ref: POLICY_REF.to_string(),
        policy_authority_ref: AUTH_REF.to_string(),
        is_enabled: true,
        is_override_builtin_rescue_requested: false,
        requested_allowlist_removals: vec!["onixos-rescue-iroh".to_string()],
        pinned_rescue_digests: sample_pinned_digests(),
        allow_mantle_store_prefix: true,
        revocation_slo_ms: 100,
    };
    assert_eq!(
        validate_auto_containment_policy_update(&strip_attempt),
        Err(ContainmentPolicyError::ProtectedRescueInvariantViolation)
    );

    let override_attempt = AutoContainmentPolicyUpdate {
        is_override_builtin_rescue_requested: true,
        requested_allowlist_removals: Vec::new(),
        ..strip_attempt
    };
    assert_eq!(
        validate_auto_containment_policy_update(&override_attempt),
        Err(ContainmentPolicyError::ProtectedRescueInvariantViolation)
    );
}

// r[verify linux_ebpf_observability.protected_rescue_allowlist]
#[hegel::test(test_cases = 100, derandomize = true, database = None)]
fn hegel_verified_protected_rescue_entries_never_quarantine_and_spoofed_paths_never_exempt(tc: hegel::TestCase) {
    let policy = admitted_policy();
    let auth = valid_authority();
    let idx =
        tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(PROTECTED_RESCUE_ALLOWLIST.len() - 1));
    let entry = &PROTECTED_RESCUE_ALLOWLIST[idx];
    let tty_num = tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(9));
    let is_spoofed = tc.draw(hegel::generators::booleans());
    let is_anomaly_flagged = tc.draw(hegel::generators::booleans());

    let unit_name = match entry.unit_match {
        ProtectedUnitMatch::Exact(exact) => exact.to_string(),
        ProtectedUnitMatch::Prefix(prefix) => format!("{prefix}{tty_num}.service"),
    };
    let verified_path = format!(
        "/nix/store/0123456789abcdef0123456789abcdef-{}{}",
        entry.rescue_id, entry.required_store_binary_suffix
    );
    let executable_path = if is_spoofed {
        format!("/tmp/spoof-{tty_num}{}", entry.required_store_binary_suffix)
    } else {
        verified_path
    };

    let obs = EbpfContainmentObservation {
        window_ref: WINDOW_REF.to_string(),
        window_status: EbpfObservationWindowStatus::Complete,
        observed_at_tick: 250,
        unit_name,
        cgroup_path: entry.cgroup_prefix.to_string(),
        spoofable_comm: entry.rescue_id.to_string(),
        executable_path,
        expected_binary_digest_ref: Some(RESCUE_DIGEST.to_string()),
        observed_binary_digest_ref: Some(RESCUE_DIGEST.to_string()),
        is_anomaly_flagged,
        active_lease_refs: vec!["lease-x".to_string()],
        active_session_refs: Vec::new(),
        active_stream_refs: Vec::new(),
        active_assertion_refs: Vec::new(),
    };

    let decision = evaluate_ebpf_containment(&policy, Some(&auth), &obs, 250).expect("eval");
    if is_spoofed {
        assert!(matches!(decision, ContainmentDecision::QuarantineAndRevoke(_)));
    } else {
        assert!(matches!(
            decision,
            ContainmentDecision::ProtectedRescueExempt { rescue_id, .. } if rescue_id == entry.rescue_id
        ));
    }
}

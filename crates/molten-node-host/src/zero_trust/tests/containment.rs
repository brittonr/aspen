//! Read-only eBPF containment bridge and `PROTECTED_RESCUE_ALLOWLIST` tests.

use super::super::*;

#[derive(Default)]
struct TestQuarantinePort {
    quarantined: Vec<String>,
    mutate_bpf: bool,
}

impl HostUnitQuarantinePort for TestQuarantinePort {
    fn quarantine_unit(
        &mut self,
        request: QuarantineUnitRequest<'_>,
    ) -> Result<UnitQuarantineReceipt, ContainmentError> {
        self.quarantined.push(request.unit_name.to_owned());
        Ok(UnitQuarantineReceipt {
            unit_name: request.unit_name.to_owned(),
            cgroup_path: request.cgroup_path.to_owned(),
            authority_ref: request.authority_ref.to_owned(),
            is_frozen_and_isolated: true,
            mutated_bpf_loader_state: self.mutate_bpf,
            quarantine_receipt_ref: super::REF_E.to_owned(),
        })
    }
}

struct TestRevocationPort {
    calls: u64,
    propagation_ms: u64,
}

impl HostContainmentRevocationPort for TestRevocationPort {
    fn revoke_unit_capabilities(
        &mut self,
        plan: &ContainmentActionPlan,
    ) -> Result<ContainmentRevocationReceipt, ContainmentError> {
        self.calls = self.calls.saturating_add(1);
        Ok(ContainmentRevocationReceipt {
            plan_ref: plan.plan_ref.clone(),
            revoked_capability_count: plan.revoke_lease_refs.len() as u64,
            fenced_stream_count: plan.fence_stream_refs.len() as u64,
            retracted_assertion_count: plan.retract_assertion_refs.len() as u64,
            observed_propagation_ms: self.propagation_ms,
            revocation_receipt_ref: super::REF_F.to_owned(),
        })
    }
}

fn observation_for_rescue_entry(
    entry: &molten_service_fsm_core::auto_containment::ProtectedRescueEntry,
    now_secs: u64,
) -> EbpfContainmentObservation {
    let unit_name = match entry.unit_match {
        molten_service_fsm_core::auto_containment::ProtectedUnitMatch::Exact(name) => name.to_owned(),
        molten_service_fsm_core::auto_containment::ProtectedUnitMatch::Prefix(prefix) => {
            format!("{prefix}0.service")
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
    EbpfContainmentObservation {
        window_ref: super::REF_C.to_owned(),
        window_status: EbpfObservationWindowStatus::Complete,
        observed_at_tick: now_secs,
        unit_name,
        cgroup_path,
        spoofable_comm: String::from("rescue"),
        executable_path: exec_path,
        expected_binary_digest_ref: Some(super::REF_D.to_owned()),
        observed_binary_digest_ref: Some(super::REF_D.to_owned()),
        is_anomaly_flagged: true,
        active_lease_refs: vec![String::from("rescue-cap")],
        active_session_refs: vec![String::from("rescue-sess")],
        active_stream_refs: vec![String::from("rescue-stream")],
        active_assertion_refs: vec![String::from("rescue-assert")],
    }
}

fn spoofed_user_slice_observation(now_secs: u64) -> EbpfContainmentObservation {
    EbpfContainmentObservation {
        window_ref: super::REF_C.to_owned(),
        window_status: EbpfObservationWindowStatus::Complete,
        observed_at_tick: now_secs,
        unit_name: String::from("serial-getty@x.service"),
        cgroup_path: String::from("user.slice/user-1000.slice/serial-getty@x.service"),
        spoofable_comm: String::from("agetty"),
        executable_path: String::from("/dev/shm/dropper"),
        expected_binary_digest_ref: Some(super::REF_D.to_owned()),
        observed_binary_digest_ref: Some(super::REF_E.to_owned()),
        is_anomaly_flagged: true,
        active_lease_refs: vec![String::from("cap-spoof-1")],
        active_session_refs: vec![String::from("sess-1")],
        active_stream_refs: vec![String::from("stream-1")],
        active_assertion_refs: vec![String::from("assert-1")],
    }
}

// r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
// r[verify linux_ebpf_observability.protected_rescue_allowlist]
#[test]
fn ebpf_bridge_protects_all_7_rescue_entries_and_quarantines_spoofed_user_slice_unit() {
    let now_secs = 100;
    let stream = super::fixtures::connected_ebpf_stream();
    let witness = super::fixtures::mint_canonical_containment_witness(now_secs);
    let policy = admit_containment_policy_from_witness(&witness, MantleStorePrefixPolicy::Allow)
        .expect("admit policy from witness");

    let mut bridge = EbpfContainmentBridge::new(TestQuarantinePort::default(), TestRevocationPort {
        calls: 0,
        propagation_ms: 14,
    });

    for entry in PROTECTED_RESCUE_ALLOWLIST {
        let obs = observation_for_rescue_entry(entry, now_secs);
        let outcome = bridge
            .handle_observation(&stream, &policy, Some(&witness), &obs, now_secs)
            .expect("protected rescue evaluates");
        assert!(matches!(
            outcome,
            ContainmentOutcome::ProtectedRescueExempt {
                rescue_id,
                quarantine_executed: false,
                ..
            } if rescue_id == entry.rescue_id
        ));
    }
    assert!(bridge.quarantine_port().quarantined.is_empty());
    assert_eq!(bridge.revocation_port().calls, 0);

    let spoofed_user_unit = spoofed_user_slice_observation(now_secs);
    let spoof_outcome = bridge
        .handle_observation(&stream, &policy, Some(&witness), &spoofed_user_unit, now_secs)
        .expect("spoofed user.slice unit must quarantine");
    assert!(matches!(spoof_outcome, ContainmentOutcome::QuarantinedAndReadyForReplayCapture(_)));
    assert_eq!(bridge.quarantine_port().quarantined, vec!["serial-getty@x.service"]);
    assert_eq!(bridge.revocation_port().calls, 1);

    let mut bad_bpf_bridge = EbpfContainmentBridge::new(
        TestQuarantinePort {
            quarantined: Vec::new(),
            mutate_bpf: true,
        },
        TestRevocationPort {
            calls: 0,
            propagation_ms: 10,
        },
    );
    assert_eq!(
        bad_bpf_bridge.handle_observation(&stream, &policy, Some(&witness), &spoofed_user_unit, now_secs),
        Err(ContainmentError::BpfLoaderMutationForbidden)
    );
}

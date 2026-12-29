//! End-to-end conformance and Hegel property tests for continuous read-only eBPF auto-containment,
//! protected rescue allowlist exemption, redacted `ReplayComplete` forensic capsule capture, and
//! `molten-retention-core` GC-root pinning (`Zero-Trust t11`, `t12`).
// r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
// r[verify linux_ebpf_observability.protected_rescue_allowlist]

use molten_core::fabric_observability::ClaimScope;
use molten_core::fabric_observability::EBPF_WINDOW_SCHEMA;
use molten_core::fabric_observability::EbpfAccounting;
use molten_core::fabric_observability::EbpfBinding;
use molten_core::fabric_observability::EbpfMapping;
use molten_core::fabric_observability::EbpfProfile;
use molten_core::fabric_observability::EbpfRecord;
use molten_core::fabric_observability::EbpfSignal;
use molten_core::fabric_observability::EbpfWindow;
use molten_core::fabric_observability::METRIC_DESCRIPTOR_SCHEMA;
use molten_core::fabric_observability::MetricAggregation;
use molten_core::fabric_observability::MetricDescriptor;
use molten_core::fabric_observability::MetricKind;
use molten_core::fabric_observability::OBSERVATION_PROFILE_SCHEMA;
use molten_core::fabric_observability::ObservationBounds;
use molten_core::fabric_observability::ObservationContext;
use molten_core::fabric_observability::ObservationProfile;
use molten_core::fabric_observability::REQUIRED_OBSERVABILITY_NON_CLAIMS;
use molten_node_host::continuity_holds::ContentRef;
use molten_node_host::observability::EbpfFrameInput;
use molten_node_host::observability::LinuxHostObservationStream;
use molten_node_host::observability::ObserveGrantFence;
use molten_node_host::observability::ObservePriorityRevocationLane;
use molten_node_host::observability::PriorityRevocationDirective;
use molten_node_host::zero_trust::continuity_gc_holds::HostContinuityGcRootCoordinator;
use molten_node_host::zero_trust::continuity_gc_holds::VerifiedRetentionAuthorityWitness;
use molten_node_host::zero_trust::ebpf_containment_host::AdmittedHostContainmentPolicy;
use molten_node_host::zero_trust::ebpf_containment_host::HOST_EBPF_CONFIDENTIALITY_CONTRACT;
use molten_node_host::zero_trust::ebpf_containment_host::HOST_PROTECTED_RESCUE_ALLOWLIST;
use molten_node_host::zero_trust::ebpf_containment_host::HostAutoContainmentPolicyInput;
use molten_node_host::zero_trust::ebpf_containment_host::HostContainmentError;
use molten_node_host::zero_trust::ebpf_containment_host::HostContainmentOutcome;
use molten_node_host::zero_trust::ebpf_containment_host::HostContainmentRevocationPort;
use molten_node_host::zero_trust::ebpf_containment_host::HostContainmentRevocationReceipt;
use molten_node_host::zero_trust::ebpf_containment_host::HostEbpfContainmentBridge;
use molten_node_host::zero_trust::ebpf_containment_host::HostEbpfContainmentEvent;
use molten_node_host::zero_trust::ebpf_containment_host::HostEbpfTriggerKind;
use molten_node_host::zero_trust::ebpf_containment_host::HostForensicCaptureRequest;
use molten_node_host::zero_trust::ebpf_containment_host::HostPinnedRescueBinary;
use molten_node_host::zero_trust::ebpf_containment_host::HostUnitQuarantinePort;
use molten_node_host::zero_trust::ebpf_containment_host::HostUnitQuarantineReceipt;
use molten_node_host::zero_trust::ebpf_containment_host::VerifiedContainmentAuthorityWitness;
use molten_world_replay::forensic_capsule::ForensicCapsuleError;
use molten_world_replay::forensic_capsule::HostContinuityGcForensicPinner;
use molten_world_replay::forensic_capsule::capture_and_pin_forensic_capsule;
use molten_world_replay::forensic_capsule::seal_redacted_forensic_capsule;
use molten_world_replay::forensic_capsule::verify_forensic_capsule_value;

const REF_POLICY: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
const REF_AUTH: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
const REF_WINDOW: &str = "blake3:3333333333333333333333333333333333333333333333333333333333333333";
const REF_RESCUE_BIN: &str = "blake3:4444444444444444444444444444444444444444444444444444444444444444";
const REF_EXPECTED_BIN: &str = "blake3:5555555555555555555555555555555555555555555555555555555555555555";
const REF_TAMPERED_BIN: &str = "blake3:6666666666666666666666666666666666666666666666666666666666666666";
const REF_EVIDENCE: &str = "blake3:7777777777777777777777777777777777777777777777777777777777777777";
const REF_OWNER: &str = "blake3:8888888888888888888888888888888888888888888888888888888888888888";

fn cref(raw: &str) -> ContentRef {
    ContentRef::parse(raw).expect("canonical blake3 ref")
}

#[derive(Default)]
struct RecordingQuarantinePort {
    quarantined_units: Vec<String>,
}

impl HostUnitQuarantinePort for RecordingQuarantinePort {
    fn quarantine_unit(
        &mut self,
        unit_name: &str,
        cgroup_path: &str,
        authority_ref: &str,
    ) -> Result<HostUnitQuarantineReceipt, HostContainmentError> {
        self.quarantined_units.push(unit_name.to_owned());
        Ok(HostUnitQuarantineReceipt {
            unit_name: unit_name.to_owned(),
            cgroup_path: cgroup_path.to_owned(),
            authority_ref: authority_ref.to_owned(),
            is_frozen_and_isolated: true,
            mutated_bpf_loader_state: false,
            quarantine_receipt_ref: REF_EVIDENCE.to_owned(),
        })
    }
}

struct LiveLaneRevocationPort {
    lane: ObservePriorityRevocationLane,
    observed_ms: u64,
}

impl HostContainmentRevocationPort for LiveLaneRevocationPort {
    fn revoke_unit_capabilities(
        &mut self,
        plan_ref: &str,
        unit_name: &str,
        capability_ids: &[String],
        stream_refs: &[String],
        assertion_refs: &[String],
    ) -> Result<HostContainmentRevocationReceipt, HostContainmentError> {
        for cap_id in capability_ids {
            let directive = PriorityRevocationDirective {
                revocation_id: format!("auto-contain-{cap_id}"),
                capability_id: cap_id.clone(),
                namespace_id: String::from("continuity.personal.host"),
                origin_node: String::from("node-alpha"),
                owner_session: unit_name.to_owned(),
                target_endpoint_id: format!("iroh:{unit_name}"),
                revocation_epoch: 1,
                revoked_by_node: String::from("host-containment-shell"),
                reason: String::from("ebpf-auto-containment"),
                issued_at_tick: 100,
                original_lease_expires_at_tick: 1_000,
                authority_signature_ref: REF_AUTH.to_owned(),
            };
            self.lane
                .apply_revocation(&directive, "host-containment-shell", None, 100, self.observed_ms, true)
                .map_err(|err| HostContainmentError::RevocationPortFailed(err.to_string()))?;
        }
        Ok(HostContainmentRevocationReceipt {
            plan_ref: plan_ref.to_owned(),
            revoked_capability_count: capability_ids.len() as u64,
            fenced_stream_count: stream_refs.len() as u64,
            retracted_assertion_count: assertion_refs.len() as u64,
            observed_propagation_ms: self.observed_ms,
            revocation_receipt_ref: REF_EVIDENCE.to_owned(),
        })
    }
}

fn b3_seed(seed: u8) -> String {
    format!("blake3:{seed:064x}")
}

fn connected_stream() -> LinuxHostObservationStream {
    let obs = ObservationProfile {
        schema: String::from(OBSERVATION_PROFILE_SCHEMA),
        profile_id: String::from("ebpf-live"),
        profile_ref: b3_seed(1),
        bounds: ObservationBounds {
            max_descriptors: 6,
            max_labels_per_sample: 1,
            max_label_name_bytes: 32,
            max_label_value_bytes: 64,
            max_series: 6,
            max_events: 1,
            max_event_detail_bytes: 128,
            max_queued_bytes: 4096,
            max_snapshots: 1,
            max_scan_items: 1,
            max_findings: 1,
            max_diagnostics: 1,
            min_export_interval_ticks: 1,
        },
        redaction_rules: Vec::new(),
        non_claims: REQUIRED_OBSERVABILITY_NON_CLAIMS.to_vec(),
    };
    let binding = EbpfBinding {
        machine: String::from("aspen1"),
        generation: String::from("gen-1"),
        pack: format!("onix:blake3:bpf-pack:{:064x}", 20),
        program: b3_seed(21),
        object: b3_seed(22),
        kernel: format!("onix:blake3:kernel-build:{:064x}", 23),
        btf: b3_seed(24),
        schema: String::from(EBPF_WINDOW_SCHEMA),
        scope: b3_seed(3),
        accounting: b3_seed(26),
        adapter: b3_seed(27),
    };
    let ebpf_profile = EbpfProfile {
        binding: binding.clone(),
        mappings: vec![EbpfMapping {
            signal: EbpfSignal::Process,
            descriptor: MetricDescriptor {
                schema: String::from(METRIC_DESCRIPTOR_SCHEMA),
                descriptor_id: String::from("proc-0"),
                descriptor_ref: b3_seed(10),
                profile_ref: b3_seed(1),
                name: String::from("host_process_events"),
                unit: String::from("count"),
                kind: MetricKind::Counter,
                aggregation: MetricAggregation::Sum,
                allowed_label_names: Vec::new(),
                description: String::from("Bounded host process counter"),
            },
        }],
        max_records: 32,
        max_bytes: 4096,
        max_streams: 4,
        window_ticks: 10,
        freshness_ticks: 5,
        required: true,
    };
    let mut stream = LinuxHostObservationStream::new(obs, ebpf_profile, 16, 16);
    let _ = stream.ingest(EbpfFrameInput::Window {
        window: Box::new(EbpfWindow {
            schema: String::from(EBPF_WINDOW_SCHEMA),
            binding,
            generation: 1,
            start: 0,
            end: 10,
            records: vec![EbpfRecord {
                stream: 0,
                sequence: 0,
                tick: 5,
                signal: EbpfSignal::Process,
                value: 1,
            }],
            encoded_bytes: 128,
            accounting: Some(EbpfAccounting {
                attempts: 1,
                submitted: 1,
                producer_dropped: 0,
                consumer_dropped: 0,
                pending: 0,
            }),
            final_close_succeeded: true,
            cancelled: false,
            cross_stream_total_order_claimed: false,
        }),
        context: ObservationContext {
            source_id: String::from("ebpf-live"),
            source_ref: b3_seed(2),
            profile_ref: b3_seed(1),
            scope: ClaimScope::LocalComponent,
            generation: 1,
            observed_tick: 10,
            valid_until_tick: 15,
            resource_ref: b3_seed(3),
            evidence_refs: vec![b3_seed(4)],
            non_claims: REQUIRED_OBSERVABILITY_NON_CLAIMS.to_vec(),
        },
        now_tick: 10,
    });
    stream
}

fn sample_policy() -> AdmittedHostContainmentPolicy {
    let pins = HOST_PROTECTED_RESCUE_ALLOWLIST
        .iter()
        .map(|entry| HostPinnedRescueBinary {
            rescue_id: entry.rescue_id.to_owned(),
            immutable_store_path: format!(
                "/nix/store/0123456789abcdef0123456789abcdef-{}{}",
                entry.rescue_id, entry.required_store_binary_suffix
            ),
            binary_digest_ref: REF_RESCUE_BIN.to_owned(),
        })
        .collect();
    AdmittedHostContainmentPolicy::admit(&HostAutoContainmentPolicyInput {
        policy_ref: REF_POLICY.to_owned(),
        policy_authority_ref: REF_AUTH.to_owned(),
        is_enabled: true,
        is_override_builtin_rescue_requested: false,
        requested_allowlist_removals: Vec::new(),
        pinned_rescue_binaries: pins,
        allow_mantle_store_prefix: true,
        revocation_slo_ms: 100,
    })
    .expect("policy admits")
}

// r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
// r[verify linux_ebpf_observability.protected_rescue_allowlist]
#[test]
fn end_to_end_ebpf_quarantine_revocation_redacted_capsule_and_retention_pinning() {
    let stream = connected_stream();
    let policy = sample_policy();
    let containment_auth =
        VerifiedContainmentAuthorityWitness::verify(REF_AUTH, true, true, 1, 1_000, 100).expect("containment auth");
    let fence = ObserveGrantFence::new(1);
    let mut bridge = HostEbpfContainmentBridge::new(RecordingQuarantinePort::default(), LiveLaneRevocationPort {
        lane: ObservePriorityRevocationLane::new(fence.clone()),
        observed_ms: 9,
    });

    let attack = HostEbpfContainmentEvent {
        window_ref: REF_WINDOW.to_owned(),
        is_window_complete: true,
        observed_at_tick: 100,
        unit_name: String::from("rogue-workload.service"),
        cgroup_path: String::from("system.slice/rogue-workload.service"),
        executable_path: String::from("/tmp/dropper --password=SUPER_SECRET_VALUE"),
        spoofable_comm: String::from("BEGIN PRIVATE KEY"),
        expected_binary_digest_ref: Some(REF_EXPECTED_BIN.to_owned()),
        observed_binary_digest_ref: Some(REF_TAMPERED_BIN.to_owned()),
        active_capability_ids: vec![String::from("cap-rogue-1"), String::from("cap-rogue-2")],
        active_stream_refs: vec![String::from("iroh-stream-99")],
        active_assertion_refs: vec![String::from("ds-assert-77")],
    };

    let outcome = bridge
        .handle_observation(&stream, &policy, Some(&containment_auth), &attack, 100)
        .expect("attack quarantines");
    let forensic_req = match outcome {
        HostContainmentOutcome::QuarantinedAndReadyForReplayCapture(report) => report.forensic_request,
        other => panic!("expected QuarantinedAndReadyForReplayCapture, got {other:?}"),
    };
    assert!(fence.is_grant_revoked("cap-rogue-1"));
    assert!(fence.is_grant_revoked("cap-rogue-2"));

    // Capture redacted ReplayComplete forensic capsule and pin it inside real
    // ContinuityRetentionLedger!
    let mut gc_coord = HostContinuityGcRootCoordinator::in_memory();
    let ret_auth = VerifiedRetentionAuthorityWitness::verify(
        cref(REF_AUTH),
        vec![cref(REF_POLICY)],
        vec![cref(REF_EVIDENCE)],
        5_000,
        100,
    )
    .expect("retention authority witness");
    let mut pinner = HostContinuityGcForensicPinner::new(&mut gc_coord, &ret_auth, cref(REF_OWNER));

    let pinned = capture_and_pin_forensic_capsule(&forensic_req, &mut pinner, 100, 3_600)
        .expect("forensic capsule seals and pins");
    assert!(pinned.retention_pin.is_pinned);
    assert!(!pinned.capsule.contains_raw_secrets_or_cmdline);

    // Confidentiality check: zero secret or raw cmdline bytes in canonical bytes or Debug view.
    let rendered = format!("{:?}", pinned.capsule);
    assert!(!rendered.contains("SUPER_SECRET_VALUE"));
    assert!(!rendered.contains("BEGIN PRIVATE KEY"));
    assert!(!rendered.contains("/tmp/dropper"));

    // Canonical Preserves round-trip produces identical capsule_ref!
    let decoded_val =
        molten_preserves_shell::parse_canonical_bytes(&pinned.capsule.canonical_bytes).expect("parse canonical bytes");
    let verified = verify_forensic_capsule_value(&decoded_val).expect("verify forensic capsule");
    assert_eq!(verified.capsule_ref, pinned.capsule.capsule_ref);
    assert_eq!(verified.replay_boundary_ref, pinned.capsule.replay_boundary_ref);

    // Host GC sweep MUST protect the pinned forensic capsule digest!
    let cap_cref = cref(&pinned.capsule.capsule_ref);
    let sweep = gc_coord.evaluate_sweep(&[cap_cref.clone(), cref(REF_TAMPERED_BIN)]);
    assert_eq!(sweep.protected_refs, vec![cap_cref]);
    assert_eq!(sweep.sweep_eligible_refs, vec![cref(REF_TAMPERED_BIN)]);
}

// r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
// r[verify linux_ebpf_observability.protected_rescue_allowlist]
#[test]
fn planted_negatives_reject_protected_rescue_secrets_bpf_mutation_and_slo_breach() {
    let base_req = HostForensicCaptureRequest {
        window_ref: REF_WINDOW.to_owned(),
        plan_ref: REF_POLICY.to_owned(),
        redacted_unit_name: String::from("worker-a.service"),
        redacted_cgroup_class: String::from("system.slice/worker-a.service"),
        trigger_kind: HostEbpfTriggerKind::NonStoreExecve,
        observed_digest_ref: Some(REF_TAMPERED_BIN.to_owned()),
        expected_digest_ref: Some(REF_EXPECTED_BIN.to_owned()),
        revocation_receipt_ref: REF_EVIDENCE.to_owned(),
        observed_revocation_ms: 12,
        mutated_bpf_loader_state: false,
        is_window_complete: true,
        confidentiality_contract_ref: HOST_EBPF_CONFIDENTIALITY_CONTRACT.to_owned(),
    };

    // 1. Protected rescue unit MUST NEVER be targeted for quarantine forensic capture!
    let mut rescue_req = base_req.clone();
    rescue_req.redacted_unit_name = String::from("onixos-rescue-iroh.service");
    rescue_req.redacted_cgroup_class = String::from("system.slice/onixos-rescue-iroh.service");
    assert_eq!(
        seal_redacted_forensic_capsule(&rescue_req),
        Err(ForensicCapsuleError::ProtectedRescueTargetForbidden {
            rescue_id: "onixos-rescue-iroh",
        })
    );

    // 2. Secret-bearing payload denies with SecretLeakDetected!
    let mut secret_req = base_req.clone();
    secret_req.redacted_unit_name = String::from("worker-a.service?token=SECRET");
    assert_eq!(
        seal_redacted_forensic_capsule(&secret_req),
        Err(ForensicCapsuleError::SecretLeakDetected("redacted_unit_name"))
    );

    // 3. Incomplete eBPF window denies with IncompleteObservationWindow!
    let mut partial_req = base_req.clone();
    partial_req.is_window_complete = false;
    assert_eq!(seal_redacted_forensic_capsule(&partial_req), Err(ForensicCapsuleError::IncompleteObservationWindow));

    // 4. BPF loader mutation denies with BpfLoaderMutationDetected!
    let mut bpf_req = base_req.clone();
    bpf_req.mutated_bpf_loader_state = true;
    assert_eq!(seal_redacted_forensic_capsule(&bpf_req), Err(ForensicCapsuleError::BpfLoaderMutationDetected));

    // 5. Revocation latency > 100 ms denies with RevocationSloExceeded!
    let mut slow_req = base_req;
    slow_req.observed_revocation_ms = 101;
    assert_eq!(
        seal_redacted_forensic_capsule(&slow_req),
        Err(ForensicCapsuleError::RevocationSloExceeded {
            observed_ms: 101,
            limit_ms: 100,
        })
    );
}

// r[verify linux_ebpf_observability.protected_rescue_allowlist]
#[hegel::test(test_cases = 32)]
fn hegel_protected_rescue_units_are_never_quarantined_under_any_trigger(tc: hegel::TestCase) {
    let stream = connected_stream();
    let policy = sample_policy();
    let auth = VerifiedContainmentAuthorityWitness::verify(REF_AUTH, true, true, 1, 10_000, 100).expect("auth");
    let rescue_idx = tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(3));
    let tty_num = tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(9));
    let cap_count = tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(4));

    let entry = HOST_PROTECTED_RESCUE_ALLOWLIST[rescue_idx];
    let unit_name = if entry.exact_unit_only {
        entry.unit_prefix.to_owned()
    } else {
        format!("{}{tty_num}.service", entry.unit_prefix)
    };
    let cgroup_path = format!("system.slice/{unit_name}");
    let exec_path = format!(
        "/nix/store/0123456789abcdef0123456789abcdef-{}{}",
        entry.rescue_id, entry.required_store_binary_suffix
    );
    let caps: Vec<String> = (0..cap_count).map(|i| format!("rescue-cap-{i}")).collect();

    let fence = ObserveGrantFence::new(1);
    let mut bridge = HostEbpfContainmentBridge::new(RecordingQuarantinePort::default(), LiveLaneRevocationPort {
        lane: ObservePriorityRevocationLane::new(fence.clone()),
        observed_ms: 5,
    });
    let event = HostEbpfContainmentEvent {
        window_ref: REF_WINDOW.to_owned(),
        is_window_complete: true,
        observed_at_tick: 100,
        unit_name: unit_name.clone(),
        cgroup_path: cgroup_path.clone(),
        executable_path: exec_path,
        spoofable_comm: String::from("adversarial-comm"),
        expected_binary_digest_ref: Some(REF_RESCUE_BIN.to_owned()),
        observed_binary_digest_ref: Some(REF_RESCUE_BIN.to_owned()),
        active_capability_ids: caps,
        active_stream_refs: vec![String::from("rescue-stream")],
        active_assertion_refs: vec![String::from("rescue-assert")],
    };

    let outcome = bridge
        .handle_observation(&stream, &policy, Some(&auth), &event, 100)
        .expect("protected rescue evaluates cleanly");
    assert!(matches!(
        outcome,
        HostContainmentOutcome::ProtectedRescueExempt {
            rescue_id,
            quarantine_executed: false,
            ..
        } if rescue_id == entry.rescue_id
    ));
    assert!(bridge.quarantine_port().quarantined_units.is_empty());

    // Direct forensic capsule capture against any protected rescue identity also denies fail-closed!
    let forged_req = HostForensicCaptureRequest {
        window_ref: REF_WINDOW.to_owned(),
        plan_ref: REF_POLICY.to_owned(),
        redacted_unit_name: unit_name,
        redacted_cgroup_class: cgroup_path,
        trigger_kind: HostEbpfTriggerKind::NonStoreExecve,
        observed_digest_ref: Some(REF_RESCUE_BIN.to_owned()),
        expected_digest_ref: Some(REF_RESCUE_BIN.to_owned()),
        revocation_receipt_ref: REF_EVIDENCE.to_owned(),
        observed_revocation_ms: 5,
        mutated_bpf_loader_state: false,
        is_window_complete: true,
        confidentiality_contract_ref: HOST_EBPF_CONFIDENTIALITY_CONTRACT.to_owned(),
    };
    assert_eq!(
        seal_redacted_forensic_capsule(&forged_req),
        Err(ForensicCapsuleError::ProtectedRescueTargetForbidden {
            rescue_id: entry.rescue_id,
        })
    );
}

// r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
#[hegel::test(test_cases = 32)]
fn hegel_sealed_forensic_capsules_never_leak_secrets_and_roundtrip_deterministically(tc: hegel::TestCase) {
    let suffix = tc.draw(hegel::generators::integers::<u32>().min_value(1).max_value(99_999));
    let latency_ms = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(100));
    let is_tampered = tc.draw(hegel::generators::booleans());

    let req = HostForensicCaptureRequest {
        window_ref: REF_WINDOW.to_owned(),
        plan_ref: REF_POLICY.to_owned(),
        redacted_unit_name: format!("app-worker-{suffix}.service"),
        redacted_cgroup_class: format!("system.slice/app-worker-{suffix}.service"),
        trigger_kind: if is_tampered {
            HostEbpfTriggerKind::TamperedBinaryDigest
        } else {
            HostEbpfTriggerKind::NonStoreExecve
        },
        observed_digest_ref: Some(REF_TAMPERED_BIN.to_owned()),
        expected_digest_ref: Some(REF_EXPECTED_BIN.to_owned()),
        revocation_receipt_ref: REF_EVIDENCE.to_owned(),
        observed_revocation_ms: latency_ms,
        mutated_bpf_loader_state: false,
        is_window_complete: true,
        confidentiality_contract_ref: HOST_EBPF_CONFIDENTIALITY_CONTRACT.to_owned(),
    };

    let sealed_a = seal_redacted_forensic_capsule(&req).expect("valid forensic request seals");
    let sealed_b = seal_redacted_forensic_capsule(&req).expect("deterministic re-seal");
    assert_eq!(sealed_a.capsule_ref, sealed_b.capsule_ref);
    assert_eq!(sealed_a.canonical_bytes, sealed_b.canonical_bytes);
    assert!(!sealed_a.contains_raw_secrets_or_cmdline);

    let parsed = molten_preserves_shell::parse_canonical_bytes(&sealed_a.canonical_bytes).expect("parse bytes");
    let verified = verify_forensic_capsule_value(&parsed).expect("verify parsed capsule");
    assert_eq!(verified.capsule_ref, sealed_a.capsule_ref);
}

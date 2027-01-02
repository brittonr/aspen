//! Shared eBPF stream and canonical containment witness fixtures for Zero-Trust host tests.

use molten_capability_authority_core::zero_trust::HardwareAttestationVerifierPort;

struct TestWiredHwAttestationVerifier;

impl HardwareAttestationVerifierPort for TestWiredHwAttestationVerifier {
    fn is_hardware_backed(&self) -> bool {
        true
    }

    fn verify_hardware_attestation(
        &self,
        _evidence: &molten_capability_authority_core::zero_trust::UntrustedHardwareAttestationEvidence,
        _expected_request_digest_ref: &str,
    ) -> core::result::Result<(), molten_capability_authority_core::zero_trust::HardwareAttestationError> {
        Ok(())
    }
}

fn sample_observation_profile() -> molten_core::fabric_observability::ObservationProfile {
    molten_core::fabric_observability::ObservationProfile {
        schema: String::from(molten_core::fabric_observability::OBSERVATION_PROFILE_SCHEMA),
        profile_id: String::from("ebpf-live"),
        profile_ref: super::b3_seed(1),
        bounds: molten_core::fabric_observability::ObservationBounds {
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
            min_export_cadence_ticks: 1,
        },
        redaction_rules: Vec::new(),
        non_claims: molten_core::fabric_observability::REQUIRED_OBSERVABILITY_NON_CLAIMS.to_vec(),
    }
}

fn sample_ebpf_binding() -> molten_core::fabric_observability::EbpfBinding {
    molten_core::fabric_observability::EbpfBinding {
        machine: String::from("aspen1"),
        generation: String::from("gen-1"),
        pack: format!("onix:blake3:bpf-pack:{:064x}", 20),
        program: super::b3_seed(21),
        object: super::b3_seed(22),
        kernel: format!("onix:blake3:kernel-build:{:064x}", 23),
        btf: super::b3_seed(24),
        schema: String::from(molten_core::fabric_observability::EBPF_WINDOW_SCHEMA),
        scope: super::b3_seed(3),
        accounting: super::b3_seed(26),
        adapter: super::b3_seed(27),
    }
}

fn sample_ebpf_profile(
    binding: molten_core::fabric_observability::EbpfBinding,
) -> molten_core::fabric_observability::EbpfProfile {
    molten_core::fabric_observability::EbpfProfile {
        binding,
        mappings: vec![molten_core::fabric_observability::EbpfMapping {
            signal: molten_core::fabric_observability::EbpfSignal::Process,
            descriptor: molten_core::fabric_observability::MetricDescriptor {
                schema: String::from(molten_core::fabric_observability::METRIC_DESCRIPTOR_SCHEMA),
                descriptor_id: String::from("proc-0"),
                descriptor_ref: super::b3_seed(10),
                profile_ref: super::b3_seed(1),
                name: String::from("host_process_events"),
                unit: String::from("count"),
                kind: molten_core::fabric_observability::MetricKind::Counter,
                aggregation: molten_core::fabric_observability::MetricAggregation::Sum,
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
    }
}

fn sample_ebpf_window(
    binding: molten_core::fabric_observability::EbpfBinding,
) -> molten_core::fabric_observability::EbpfWindow {
    molten_core::fabric_observability::EbpfWindow {
        schema: String::from(molten_core::fabric_observability::EBPF_WINDOW_SCHEMA),
        binding,
        generation: 1,
        start: 0,
        end: 10,
        records: vec![molten_core::fabric_observability::EbpfRecord {
            stream: 0,
            sequence: 0,
            tick: 5,
            signal: molten_core::fabric_observability::EbpfSignal::Process,
            value: 1,
        }],
        encoded_bytes: 128,
        accounting: Some(molten_core::fabric_observability::EbpfAccounting {
            attempts: 1,
            submitted: 1,
            producer_dropped: 0,
            consumer_dropped: 0,
            pending: 0,
        }),
        final_close_succeeded: true,
        cancelled: false,
        cross_stream_total_order_claimed: false,
    }
}

pub(super) fn connected_ebpf_stream() -> crate::observability::LinuxObservationStream {
    let binding = sample_ebpf_binding();
    let mut stream = crate::observability::LinuxObservationStream::new(
        sample_observation_profile(),
        sample_ebpf_profile(binding.clone()),
        crate::observability::EbpfStreamRetention {
            max_projections: 16,
            max_gaps: 16,
        },
    );
    let outcome = stream.ingest(crate::observability::EbpfFrameInput::Window {
        window: Box::new(sample_ebpf_window(binding)),
        context: molten_core::fabric_observability::ObservationContext {
            source_id: String::from("ebpf-live"),
            source_ref: super::b3_seed(2),
            profile_ref: super::b3_seed(1),
            scope: molten_core::fabric_observability::ClaimScope::LocalComponent,
            generation: 1,
            observed_tick: 10,
            valid_until_tick: 15,
            resource_ref: super::b3_seed(3),
            evidence_refs: vec![super::b3_seed(4)],
            non_claims: molten_core::fabric_observability::REQUIRED_OBSERVABILITY_NON_CLAIMS.to_vec(),
        },
        now_tick: 10,
    });
    assert!(matches!(outcome, crate::observability::EbpfIngestOutcome::Projected {
        state: crate::observability::EbpfStreamState::Connected { generation: 1 },
        ..
    }));
    assert_eq!(stream.ingested_projections(), 1);
    stream
}

fn sample_containment_request(
    now_secs: u64,
) -> molten_capability_authority_core::zero_trust::AutoContainmentPolicyRequest {
    let pins: Vec<_> = molten_capability_authority_core::zero_trust::PROTECTED_RESCUE_ALLOWLIST
        .iter()
        .map(|entry| molten_capability_authority_core::zero_trust::PinnedRescueDigestBinding {
            rescue_id: entry.rescue_id.to_owned(),
            immutable_store_path: format!(
                "/nix/store/0123456789abcdef0123456789abcdef-{}{}",
                entry.rescue_id, entry.required_store_binary_suffix
            ),
            binary_digest_ref: super::REF_D.to_owned(),
        })
        .collect();
    assert_eq!(pins.len(), molten_capability_authority_core::zero_trust::PROTECTED_RESCUE_ALLOWLIST.len());
    assert!(!pins.is_empty());
    let token = molten_capability_authority_core::credential::tokens::GrantToken {
        token_kind: String::from("authority-token"),
        issuer_ref: super::REF_A.to_owned(),
        holder_ref: super::REF_B.to_owned(),
        session_ref: super::REF_C.to_owned(),
        context_ref: super::REF_D.to_owned(),
        resource_ref: super::REF_E.to_owned(),
        ability: String::from(molten_capability_authority_core::zero_trust::CONTAINMENT_POLICY_AUTHORITY_ABILITY),
        scope: String::from("host:node-alpha"),
        attenuation: String::from("attenuated"),
        caveats: vec![String::from("hw-attested")],
        expires_at_tick: now_secs + 600,
        revoked_refs: Vec::new(),
        policy_refs: vec![super::REF_A.to_owned()],
        resource_refs: vec![super::REF_E.to_owned()],
        delegation_refs: vec![super::REF_F.to_owned()],
        evidence_refs: vec![super::REF_C.to_owned()],
    };
    let proofset = molten_capability_authority_core::credential::tokens::GrantProofset {
        holder_ref: super::REF_B.to_owned(),
        session_ref: super::REF_C.to_owned(),
        context_ref: super::REF_D.to_owned(),
        tokens: vec![token],
        policy_refs: vec![super::REF_A.to_owned()],
        resource_refs: vec![super::REF_E.to_owned()],
        revocation_refs: Vec::new(),
        evidence_refs: vec![super::REF_C.to_owned()],
    };
    molten_capability_authority_core::zero_trust::AutoContainmentPolicyRequest {
        policy_ref: super::REF_A.to_owned(),
        is_enabled: true,
        forbids_bpf_loader_mutation: true,
        is_override_builtin_rescue_requested: false,
        requested_allowlist_removals: Vec::new(),
        pinned_rescue_digests: pins,
        revocation_slo_ms: 100,
        granted_at_secs: now_secs,
        expires_at_secs: now_secs + 600,
        authority_proofset: proofset,
        authority_request: molten_capability_authority_core::credential::tokens::GrantRequest {
            holder_ref: super::REF_B.to_owned(),
            session_ref: super::REF_C.to_owned(),
            context_ref: super::REF_D.to_owned(),
            resource_ref: super::REF_E.to_owned(),
            ability: String::from(molten_capability_authority_core::zero_trust::CONTAINMENT_POLICY_AUTHORITY_ABILITY),
            scope: String::from("host:node-alpha"),
            at_tick: now_secs,
            required_policy_refs: vec![super::REF_A.to_owned()],
            required_resource_refs: vec![super::REF_E.to_owned()],
            required_token_kind: Some(String::from("authority-token")),
            caveat_context: vec![String::from("hw-attested")],
        },
    }
}

pub(super) fn mint_canonical_containment_witness(
    now_secs: u64,
) -> molten_capability_authority_core::zero_trust::AutoContainmentPolicyWitness {
    let request = sample_containment_request(now_secs);
    let digest = request.canonical_policy_update_digest_ref();
    let evidence = molten_capability_authority_core::zero_trust::UntrustedHardwareAttestationEvidence {
        root_kind: molten_capability_authority_core::zero_trust::HardwareAttestationRootKind::Tpm2UkiSiliconToCommit,
        cohort_ref: String::from("cohort-home"),
        request_digest_ref: digest.clone(),
        attestation_payload_bytes: b"tpm2-quote-payload".to_vec(),
        attested_at_secs: now_secs,
    };
    let hw_witness = molten_capability_authority_core::zero_trust::verify_hardware_attestation_evidence(
        &TestWiredHwAttestationVerifier,
        &evidence,
        &digest,
        now_secs,
    )
    .expect("hardware attestation witness");
    let (witness, _receipt) = molten_capability_authority_core::zero_trust::admit_auto_containment_policy(
        &request,
        Some(&hw_witness),
        now_secs,
    )
    .expect("canonical containment policy authority witness");
    assert!(!witness.witness_ref().is_empty());
    assert_eq!(witness.policy_ref(), super::REF_A);
    witness
}

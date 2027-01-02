//! Live continuous Linux eBPF stream ingestion, collector kill/truncation/malformed handling,
//! and generation-rollover restart recovery tests for C6.
// r[verify molten.linux_ebpf_observability.continuous_bounded_stream]

fn b3(seed: u8) -> String {
    format!("blake3:{seed:064x}")
}

fn build_obs_profile() -> molten_core::fabric_observability::ObservationProfile {
    molten_core::fabric_observability::ObservationProfile {
        schema: molten_core::fabric_observability::OBSERVATION_PROFILE_SCHEMA.to_string(),
        profile_id: "ebpf-live-c6".to_string(),
        profile_ref: b3(1),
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

fn build_ebpf_binding_and_profile()
-> (molten_core::fabric_observability::EbpfBinding, molten_core::fabric_observability::EbpfProfile) {
    let binding = molten_core::fabric_observability::EbpfBinding {
        machine: "aspen-live-node".to_string(),
        generation: "gen-1".to_string(),
        pack: format!("onix:blake3:bpf-pack:{:064x}", 20),
        program: b3(21),
        object: b3(22),
        kernel: format!("onix:blake3:kernel-build:{:064x}", 23),
        btf: b3(24),
        schema: molten_core::fabric_observability::EBPF_WINDOW_SCHEMA.to_string(),
        scope: b3(3),
        accounting: b3(26),
        adapter: b3(27),
    };
    let ebpf_profile = molten_core::fabric_observability::EbpfProfile {
        binding: binding.clone(),
        mappings: vec![molten_core::fabric_observability::EbpfMapping {
            signal: molten_core::fabric_observability::EbpfSignal::Process,
            descriptor: molten_core::fabric_observability::MetricDescriptor {
                schema: molten_core::fabric_observability::METRIC_DESCRIPTOR_SCHEMA.to_string(),
                descriptor_id: "proc-live".to_string(),
                descriptor_ref: b3(10),
                profile_ref: b3(1),
                name: "host_process_events".to_string(),
                unit: "count".to_string(),
                kind: molten_core::fabric_observability::MetricKind::Counter,
                aggregation: molten_core::fabric_observability::MetricAggregation::Sum,
                allowed_label_names: Vec::new(),
                description: "Bounded host process counter".to_string(),
            },
        }],
        max_records: 32,
        max_bytes: 4096,
        max_streams: 4,
        window_ticks: 10,
        freshness_ticks: 5,
        required: true,
    };
    debug_assert_eq!(ebpf_profile.binding, binding);
    debug_assert!(!ebpf_profile.mappings.is_empty());
    (binding, ebpf_profile)
}

fn build_window_and_context(
    binding: molten_core::fabric_observability::EbpfBinding,
    generation: u64,
) -> (molten_core::fabric_observability::EbpfWindow, molten_core::fabric_observability::ObservationContext) {
    let window = molten_core::fabric_observability::EbpfWindow {
        schema: molten_core::fabric_observability::EBPF_WINDOW_SCHEMA.to_string(),
        binding,
        generation,
        start: 0,
        end: 10,
        records: vec![molten_core::fabric_observability::EbpfRecord {
            stream: 0,
            sequence: 0,
            tick: 5,
            signal: molten_core::fabric_observability::EbpfSignal::Process,
            value: 11,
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
    };
    let context = molten_core::fabric_observability::ObservationContext {
        source_id: "ebpf-live-c6".to_string(),
        source_ref: b3(2),
        profile_ref: b3(1),
        scope: molten_core::fabric_observability::ClaimScope::LocalComponent,
        generation,
        observed_tick: 10,
        valid_until_tick: 15,
        resource_ref: b3(3),
        evidence_refs: vec![b3(4)],
        non_claims: molten_core::fabric_observability::REQUIRED_OBSERVABILITY_NON_CLAIMS.to_vec(),
    };
    debug_assert_eq!(window.generation, generation);
    debug_assert_eq!(context.generation, generation);
    (window, context)
}

#[test]
fn live_ebpf_stream_kill_truncation_malformed_and_generation_restart_recovery() {
    let obs = build_obs_profile();
    let (binding, ebpf) = build_ebpf_binding_and_profile();
    let (window1, ctx1) = build_window_and_context(binding.clone(), 1);
    let mut stream = molten_node_host::observability::LinuxObservationStream::new(
        obs,
        ebpf,
        molten_node_host::observability::EbpfStreamRetention {
            max_projections: 8,
            max_gaps: 8,
        },
    );
    assert_eq!(stream.state(), molten_node_host::observability::EbpfStreamState::AwaitingInitialFrame);

    let first = stream.ingest(molten_node_host::observability::EbpfFrameInput::Window {
        window: Box::new(window1),
        context: ctx1,
        now_tick: 10,
    });
    assert!(matches!(first, molten_node_host::observability::EbpfIngestOutcome::Projected {
        state: molten_node_host::observability::EbpfStreamState::Connected { generation: 1 },
        sample_count: 1,
        complete: true,
        gap_recorded: None,
    }));

    let _ = stream.ingest(molten_node_host::observability::EbpfFrameInput::CollectorDisconnected { at_tick: 12 });
    assert_eq!(stream.state(), molten_node_host::observability::EbpfStreamState::Unavailable {
        reason: molten_node_host::observability::EbpfStreamGapReason::CollectorDisconnected,
    });
    let _ = stream.ingest(molten_node_host::observability::EbpfFrameInput::TruncatedFrame { at_tick: 13 });
    assert_eq!(stream.state(), molten_node_host::observability::EbpfStreamState::Unavailable {
        reason: molten_node_host::observability::EbpfStreamGapReason::FrameTruncated,
    });
    let _ = stream.ingest(molten_node_host::observability::EbpfFrameInput::MalformedFrame { at_tick: 14 });
    assert_eq!(stream.state(), molten_node_host::observability::EbpfStreamState::Unavailable {
        reason: molten_node_host::observability::EbpfStreamGapReason::FrameMalformed,
    });
    assert_eq!(stream.ingested_projections(), 1, "zero fabricated metrics during outage");

    let _ = stream.ingest(molten_node_host::observability::EbpfFrameInput::CollectorReconnecting { at_tick: 15 });
    assert!(matches!(stream.state(), molten_node_host::observability::EbpfStreamState::Reconnecting {
        attempt: 1,
        ..
    }));

    let (window2, ctx2) = build_window_and_context(binding, 2);
    let recovered = stream.ingest(molten_node_host::observability::EbpfFrameInput::Window {
        window: Box::new(window2),
        context: ctx2,
        now_tick: 11,
    });
    assert!(matches!(recovered, molten_node_host::observability::EbpfIngestOutcome::Projected {
        state: molten_node_host::observability::EbpfStreamState::Connected { generation: 2 },
        gap_recorded: Some(molten_node_host::observability::EbpfGapWatermark {
            reason: molten_node_host::observability::EbpfStreamGapReason::CollectorRestarted {
                previous_generation: 1,
                new_generation: 2,
            },
            ..
        }),
        ..
    }));
    assert_eq!(stream.ingested_projections(), 2);
    assert_eq!(stream.gap_watermarks().len(), 5);
}

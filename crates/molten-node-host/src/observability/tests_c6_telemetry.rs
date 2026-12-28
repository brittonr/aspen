use std::collections::BTreeSet;
use std::net::SocketAddr;

use molten_core::fabric_observability::CardinalityBudget;
use molten_core::fabric_observability::CardinalityBudgetConfig;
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
use molten_core::fabric_observability::RedactionPolicy;
use molten_dataspace_core::journal::ActorIncarnation;
use molten_dataspace_core::journal::CausalParentRef;
use molten_dataspace_core::journal::RuntimeTurnCause;

use super::*;

fn b3(seed: u8) -> String {
    format!("blake3:{seed:064x}")
}

fn sample_budget(max_series: u32, max_values: u32) -> CardinalityBudget {
    CardinalityBudget::new(CardinalityBudgetConfig {
        max_series,
        max_labels_per_series: 4,
        max_label_name_bytes: 32,
        max_label_value_bytes: 64,
        max_values_per_label_key: max_values,
    })
    .expect("valid cardinality budget")
}

// r[verify molten.fabric_observability.live_telemetry_and_causal_propagation]
#[test]
fn metrics_handler_enforces_scope_unicast_cardinality_and_zero_secret_leakage() {
    let wildcard: SocketAddr = "0.0.0.0:9090".parse().expect("addr");
    assert!(matches!(validate_unicast_bind_addr(wildcard), Err(MetricsHandlerError::WildcardBindForbidden(_))));
    let zero_port: SocketAddr = "127.0.0.1:0".parse().expect("addr");
    assert!(matches!(validate_unicast_bind_addr(zero_port), Err(MetricsHandlerError::ZeroPortForbidden(_))));

    let bind: SocketAddr = "127.0.0.1:9191".parse().expect("addr");
    let mut allowed_tokens = BTreeSet::new();
    allowed_tokens.insert(String::from("scrape-tok-1"));
    let policy = ScrapeAuthPolicy {
        required_scope: String::from(OBSERVE_METRICS_SCRAPE_SCOPE),
        allowed_tokens,
        revoked_tokens: BTreeSet::new(),
    };
    let mut handler = MetricsScrapeHandler::new(bind, policy, sample_budget(2, 2), RedactionPolicy::strict_default())
        .expect("handler");
    let valid_cap = ScrapeCapability {
        token_id: String::from("scrape-tok-1"),
        scope: String::from(OBSERVE_METRICS_SCRAPE_SCOPE),
        expires_at_ms: 20_000,
        revoked: false,
    };

    assert!(matches!(
        handler.handle_scrape(&[], None, 10_000, &[]),
        Err(MetricsHandlerError::Auth(ScrapeAuthError::MissingCapability))
    ));
    assert!(matches!(
        handler.handle_scrape(&[], Some(&valid_cap), 20_000, &[]),
        Err(MetricsHandlerError::Auth(ScrapeAuthError::ExpiredCapability))
    ));
    let mut wrong_scope = valid_cap.clone();
    wrong_scope.scope = String::from("metrics:read");
    assert!(matches!(
        handler.handle_scrape(&[], Some(&wrong_scope), 10_000, &[]),
        Err(MetricsHandlerError::Auth(ScrapeAuthError::ScopeMismatch))
    ));

    let secret_ucan = b"ucan:super-secret-bearer-token";
    let samples = vec![
        OpenMetricsSample {
            metric_name: String::from("aspen_actor_turns_total"),
            help: String::from("Actor turns."),
            metric_type: "counter",
            labels: vec![
                (String::from("actor"), String::from("a1")),
                (String::from("authorization"), String::from("ucan:super-secret-bearer-token")),
            ],
            value: 1,
        },
        OpenMetricsSample {
            metric_name: String::from("aspen_actor_turns_total"),
            help: String::from("Actor turns."),
            metric_type: "counter",
            labels: vec![(String::from("actor"), String::from("a2"))],
            value: 2,
        },
        OpenMetricsSample {
            metric_name: String::from("aspen_actor_turns_total"),
            help: String::from("Actor turns."),
            metric_type: "counter",
            labels: vec![(String::from("actor"), String::from("a3"))],
            value: 3,
        },
    ];
    let resp = handler
        .handle_scrape(&samples, Some(&valid_cap), 10_000, &[secret_ucan])
        .expect("authorized scrape");
    assert_eq!(resp.admitted_series, 2);
    assert_eq!(resp.overflow_count, 1);
    assert_eq!(resp.redacted_labels, 1);
    assert!(resp.body.contains("aspen_observability_cardinality_overflow_total"));
    assert!(resp.body.contains("[REDACTED]"));
    assert!(!resp.body.contains("super-secret-bearer-token"));
    assert!(resp.body.ends_with("# EOF\n"));
}

// r[verify molten.fabric_observability.live_telemetry_and_causal_propagation]
#[test]
fn otlp_exporter_propagates_causal_parent_scrubs_secrets_and_accounts_drops_non_blocking() {
    let exporter = NonBlockingOtlpExporter::new(2, RedactionPolicy::strict_default());
    let parent = CausalParentRef::from_bytes([0xab; 32]).expect("parent");
    let incarnation = ActorIncarnation::new("actor:orders:inc-1", 4).expect("incarnation");
    let cause = RuntimeTurnCause::external("mesh-ingress")
        .with_causal_index(Some(incarnation), Some(parent))
        .expect("indexed cause");

    for seq in 0..3_u64 {
        let span = OtlpSpanRecord::from_turn_cause(
            format!("turn-{seq}"),
            "node-a",
            "actor:orders",
            &cause,
            1_000 + seq,
            vec![
                (String::from("token"), String::from("ucan:raw-secret-jwt")),
                (String::from("hop"), format!("hop-{seq}")),
            ],
        );
        let outcome = exporter.enqueue(span);
        assert_eq!(
            outcome,
            if seq < 2 {
                OtlpEnqueueOutcome::Enqueued
            } else {
                OtlpEnqueueOutcome::EnqueuedAfterDroppingOldest
            }
        );
    }

    let ok_sink = InMemoryOtlpSink::default();
    let report = exporter.flush_once(&ok_sink, 8);
    assert_eq!(report.exported, 2);
    let exported = ok_sink.snapshot();
    assert_eq!(exported[0].span_name, "turn-1");
    assert_eq!(exported[0].causal_parent_ref, Some(parent));
    assert!(exported[0].w3c_traceparent.as_deref().unwrap_or("").starts_with("00-abab"));
    assert_eq!(exported[0].attributes[0].1, "[REDACTED]");

    let _ = exporter.enqueue(OtlpSpanRecord::from_turn_cause(
        "turn-outage",
        "node-b",
        "actor:orders",
        &cause,
        2_000,
        vec![],
    ));
    let down = UnreachableOtlpSink {
        reason: String::from("connection refused"),
    };
    let outage = exporter.flush_once(&down, 4);
    assert_eq!(outage.exported, 0);
    assert_eq!(outage.dropped_unreachable, 1);

    let acc = exporter.accounting();
    assert_eq!(acc.dropped_queue_full, 1);
    assert_eq!(acc.dropped_collector_unreachable, 1);
    assert_eq!(acc.exported_total, 2);
}

fn ebpf_fixtures() -> (ObservationProfile, EbpfProfile, EbpfWindow, ObservationContext) {
    let obs = ObservationProfile {
        schema: String::from(OBSERVATION_PROFILE_SCHEMA),
        profile_id: String::from("ebpf-live"),
        profile_ref: b3(1),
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
        program: b3(21),
        object: b3(22),
        kernel: format!("onix:blake3:kernel-build:{:064x}", 23),
        btf: b3(24),
        schema: String::from(EBPF_WINDOW_SCHEMA),
        scope: b3(3),
        accounting: b3(26),
        adapter: b3(27),
    };
    let ebpf_profile = EbpfProfile {
        binding: binding.clone(),
        mappings: vec![EbpfMapping {
            signal: EbpfSignal::Process,
            descriptor: MetricDescriptor {
                schema: String::from(METRIC_DESCRIPTOR_SCHEMA),
                descriptor_id: String::from("proc-0"),
                descriptor_ref: b3(10),
                profile_ref: b3(1),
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
    let window = EbpfWindow {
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
            value: 7,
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
    };
    let context = ObservationContext {
        source_id: String::from("ebpf-live"),
        source_ref: b3(2),
        profile_ref: b3(1),
        scope: ClaimScope::LocalComponent,
        generation: 1,
        observed_tick: 10,
        valid_until_tick: 15,
        resource_ref: b3(3),
        evidence_refs: vec![b3(4)],
        non_claims: REQUIRED_OBSERVABILITY_NON_CLAIMS.to_vec(),
    };
    (obs, ebpf_profile, window, context)
}

// r[verify molten.linux_ebpf_observability.continuous_bounded_stream]
#[test]
fn linux_ebpf_stream_handles_ingestion_disconnect_truncation_and_restart_without_fabricating() {
    let (obs, ebpf, window1, ctx1) = ebpf_fixtures();
    let mut stream = LinuxHostObservationStream::new(obs, ebpf, 4, 8);

    let first = stream.ingest(EbpfFrameInput::Window {
        window: Box::new(window1.clone()),
        context: ctx1.clone(),
        now_tick: 10,
    });
    assert!(matches!(first, EbpfIngestOutcome::Projected {
        state: EbpfStreamState::Connected { generation: 1 },
        sample_count: 1,
        complete: true,
        gap_recorded: None,
    }));

    let _ = stream.ingest(EbpfFrameInput::CollectorDisconnected { at_tick: 12 });
    assert_eq!(stream.state(), EbpfStreamState::Unavailable {
        reason: EbpfStreamGapReason::CollectorDisconnected,
    });
    let _ = stream.ingest(EbpfFrameInput::TruncatedFrame { at_tick: 13 });
    assert_eq!(stream.state(), EbpfStreamState::Unavailable {
        reason: EbpfStreamGapReason::FrameTruncated,
    });
    assert_eq!(stream.ingested_projections(), 1);

    let _ = stream.ingest(EbpfFrameInput::CollectorReconnecting { at_tick: 14 });
    assert!(matches!(stream.state(), EbpfStreamState::Reconnecting { attempt: 1, .. }));

    let mut window2 = window1;
    window2.generation = 2;
    let mut ctx2 = ctx1;
    ctx2.generation = 2;
    let recovered = stream.ingest(EbpfFrameInput::Window {
        window: Box::new(window2),
        context: ctx2,
        now_tick: 11,
    });
    assert!(matches!(recovered, EbpfIngestOutcome::Projected {
        state: EbpfStreamState::Connected { generation: 2 },
        gap_recorded: Some(EbpfGapWatermark {
            reason: EbpfStreamGapReason::CollectorRestarted {
                previous_generation: 1,
                new_generation: 2,
            },
            ..
        }),
        ..
    }));
    assert_eq!(stream.gap_watermarks().len(), 4);
}

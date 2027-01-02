#[path = "../suite/fixtures.rs"]
mod fixtures;

use super::*;

// r[verify molten.fabric_observability.live_telemetry_and_causal_propagation]
#[test]
fn metrics_handler_enforces_scope_unicast_cardinality_and_zero_secret_leakage() {
    let wildcard: std::net::SocketAddr = "0.0.0.0:9090".parse().expect("addr");
    assert!(matches!(validate_unicast_bind_addr(wildcard), Err(MetricsHandlerError::WildcardBindForbidden(_))));
    let zero_port: std::net::SocketAddr = "127.0.0.1:0".parse().expect("addr");
    assert!(matches!(validate_unicast_bind_addr(zero_port), Err(MetricsHandlerError::ZeroPortForbidden(_))));

    let (mut handler, valid_cap) = fixtures::sample_metrics_handler();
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
    let samples = fixtures::sample_actor_turn_samples();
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
    let exporter =
        NonBlockingOtlpExporter::new(2, molten_core::fabric_observability::RedactionPolicy::strict_default());
    let parent = molten_dataspace_core::journal::CausalParentRef::from_bytes([0xab; 32]).expect("parent");
    let incarnation =
        molten_dataspace_core::journal::ActorIncarnation::new("actor:orders:inc-1", 4).expect("incarnation");
    let cause = molten_dataspace_core::journal::RuntimeTurnCause::external("mesh-ingress")
        .with_causal_index(Some(incarnation), Some(parent))
        .expect("indexed cause");

    for seq in 0..3_u64 {
        let span = OtlpSpanRecord::from_turn_cause(TurnCauseSpanInput {
            span_name: format!("turn-{seq}"),
            node_id: String::from("node-a"),
            actor: String::from("actor:orders"),
            cause: &cause,
            timestamp_ms: 1_000 + seq,
            attributes: vec![
                (String::from("token"), String::from("ucan:raw-secret-jwt")),
                (String::from("hop"), format!("hop-{seq}")),
            ],
        });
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

    let _ = exporter.enqueue(OtlpSpanRecord::from_turn_cause(TurnCauseSpanInput {
        span_name: String::from("turn-outage"),
        node_id: String::from("node-b"),
        actor: String::from("actor:orders"),
        cause: &cause,
        timestamp_ms: 2_000,
        attributes: vec![],
    }));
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

// r[verify molten.linux_ebpf_observability.continuous_bounded_stream]
#[test]
fn linux_ebpf_stream_handles_ingestion_disconnect_truncation_and_restart_without_fabricating() {
    let (obs, ebpf, window1, ctx1) = fixtures::sample_ebpf_inputs();
    let mut stream = LinuxObservationStream::new(obs, ebpf, EbpfStreamRetention {
        max_projections: 4,
        max_gaps: 8,
    });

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

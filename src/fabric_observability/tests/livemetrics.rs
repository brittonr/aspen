//! Live loopback HTTP `/metrics` authorization, cardinality burst folding, non-blocking OTLP
//! outage drop accounting, and cross-node causal span correlation tests for C6.
// r[verify molten.fabric_observability.live_telemetry_and_causal_propagation]

use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;

fn parse_http_header_token(request_text: &str) -> Option<(String, String, u64)> {
    let mut token = None;
    let mut scope = None;
    let mut expires_at = 20_000_u64;
    for line in request_text.lines() {
        if let Some(rest) = line.strip_prefix("Authorization: Bearer ") {
            token = Some(rest.trim().to_string());
        } else if let Some(rest) = line.strip_prefix("X-Aspen-Scope: ") {
            scope = Some(rest.trim().to_string());
        } else if let Some(rest) = line.strip_prefix("X-Aspen-Expires-Ms: ")
            && let Ok(ms) = rest.trim().parse::<u64>()
        {
            expires_at = ms;
        }
    }
    Some((token?, scope?, expires_at))
}

async fn send_http_metrics_request(addr: std::net::SocketAddr, extra_headers: &str) -> String {
    let mut stream = tokio::net::TcpStream::connect(addr).await.expect("connect metrics loopback");
    let req = format!("GET /metrics HTTP/1.1\r\nHost: 127.0.0.1\r\n{extra_headers}\r\n");
    stream.write_all(req.as_bytes()).await.expect("write http request");
    stream.shutdown().await.expect("shutdown write half");
    let mut response = String::new();
    stream.read_to_string(&mut response).await.expect("read http response");
    response
}

fn sample_metrics_for_burst(secret_ucan: &str) -> Vec<molten_node_host::observability::OpenMetricsSample> {
    vec![
        molten_node_host::observability::OpenMetricsSample {
            metric_name: "aspen_actor_turns_total".to_string(),
            help: "Actor turns processed.".to_string(),
            metric_type: "counter",
            labels: vec![
                ("actor".to_string(), "actor-1".to_string()),
                ("authorization".to_string(), secret_ucan.to_string()),
            ],
            value: 10,
        },
        molten_node_host::observability::OpenMetricsSample {
            metric_name: "aspen_actor_turns_total".to_string(),
            help: "Actor turns processed.".to_string(),
            metric_type: "counter",
            labels: vec![("actor".to_string(), "actor-2".to_string())],
            value: 20,
        },
        molten_node_host::observability::OpenMetricsSample {
            metric_name: "aspen_actor_turns_total".to_string(),
            help: "Actor turns processed.".to_string(),
            metric_type: "counter",
            labels: vec![("actor".to_string(), "actor-3".to_string())],
            value: 30,
        },
        molten_node_host::observability::OpenMetricsSample {
            metric_name: "aspen_actor_turns_total".to_string(),
            help: "Actor turns processed.".to_string(),
            metric_type: "counter",
            labels: vec![("actor".to_string(), "actor-4".to_string())],
            value: 40,
        },
    ]
}

fn build_scrape_handler(bind_addr: std::net::SocketAddr) -> molten_node_host::observability::MetricsScrapeHandler {
    let mut allowed = std::collections::BTreeSet::new();
    allowed.insert("valid-scrape-tok".to_string());
    let mut revoked = std::collections::BTreeSet::new();
    revoked.insert("revoked-scrape-tok".to_string());
    let policy = molten_node_host::observability::ScrapeAuthPolicy {
        required_scope: molten_node_host::observability::OBSERVE_METRICS_SCRAPE_SCOPE.to_string(),
        allowed_tokens: allowed,
        revoked_tokens: revoked,
    };
    let budget = molten_core::fabric_observability::CardinalityBudget::new(
        molten_core::fabric_observability::CardinalityBudgetConfig {
            max_series: 2,
            max_labels_per_series: 4,
            max_label_name_bytes: 32,
            max_label_value_bytes: 64,
            max_values_per_label_key: 2,
        },
    )
    .expect("budget");
    debug_assert!(!policy.allowed_tokens.is_empty());
    debug_assert!(!policy.revoked_tokens.is_empty());
    molten_node_host::observability::MetricsScrapeHandler::new(
        bind_addr,
        policy,
        budget,
        molten_core::fabric_observability::RedactionPolicy::strict_default(),
    )
    .expect("handler")
}

fn spawn_metrics_http_server(
    listener: tokio::net::TcpListener,
    mut handler: molten_node_host::observability::MetricsScrapeHandler,
    samples: Vec<molten_node_host::observability::OpenMetricsSample>,
    secret_ucan: &'static str,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        for _ in 0..4 {
            let (mut socket, _) = listener.accept().await.expect("accept client");
            let mut buf = vec![0_u8; 2_048];
            let read_len = socket.read(&mut buf).await.expect("read req");
            let req_text = String::from_utf8_lossy(&buf[..read_len]);
            let cap = parse_http_header_token(&req_text).map(|(tok, scope, exp)| {
                molten_node_host::observability::ScrapeCapability {
                    token_id: tok,
                    scope,
                    expires_at_ms: exp,
                    revoked: false,
                }
            });
            let resp_text = match handler.handle_scrape(&samples, cap.as_ref(), 10_000, &[secret_ucan.as_bytes()]) {
                Ok(ok) => {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: {}\r\n\r\n{}",
                        molten_node_host::observability::OPENMETRICS_CONTENT_TYPE,
                        ok.body
                    )
                }
                Err(molten_node_host::observability::MetricsHandlerError::Auth(
                    molten_node_host::observability::ScrapeAuthError::MissingCapability,
                )) => "HTTP/1.1 401 Unauthorized\r\n\r\nmissing-capability".to_string(),
                Err(err) => format!("HTTP/1.1 403 Forbidden\r\n\r\n{err:?}"),
            };
            socket.write_all(resp_text.as_bytes()).await.expect("write resp");
        }
    })
}

#[tokio::test]
async fn live_metrics_http_auth_cardinality_burst_and_zero_secret_leakage() {
    assert!(matches!(
        molten_node_host::observability::validate_unicast_bind_addr("0.0.0.0:9090".parse().expect("wildcard")),
        Err(molten_node_host::observability::MetricsHandlerError::WildcardBindForbidden(_))
    ));
    assert!(matches!(
        molten_node_host::observability::validate_unicast_bind_addr("127.0.0.1:0".parse().expect("zero port")),
        Err(molten_node_host::observability::MetricsHandlerError::ZeroPortForbidden(_))
    ));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind loopback");
    let bind_addr = listener.local_addr().expect("local addr");
    let secret_ucan = "ucan:live-root-bearer-secret-999";
    let handler = build_scrape_handler(bind_addr);
    let server = spawn_metrics_http_server(listener, handler, sample_metrics_for_burst(secret_ucan), secret_ucan);

    let unauth = send_http_metrics_request(bind_addr, "").await;
    assert!(unauth.starts_with("HTTP/1.1 401"));
    assert!(!unauth.contains("aspen_actor_turns_total"));

    let expired = send_http_metrics_request(
        bind_addr,
        "Authorization: Bearer valid-scrape-tok\r\nX-Aspen-Scope: observe:metrics-scrape\r\nX-Aspen-Expires-Ms: 9000\r\n",
    )
    .await;
    assert!(expired.starts_with("HTTP/1.1 403"));
    assert!(!expired.contains("aspen_actor_turns_total"));

    let wrong_scope = send_http_metrics_request(
        bind_addr,
        "Authorization: Bearer valid-scrape-tok\r\nX-Aspen-Scope: metrics:read\r\nX-Aspen-Expires-Ms: 25000\r\n",
    )
    .await;
    assert!(wrong_scope.starts_with("HTTP/1.1 403"));
    assert!(!wrong_scope.contains("aspen_actor_turns_total"));

    let authorized = send_http_metrics_request(
        bind_addr,
        "Authorization: Bearer valid-scrape-tok\r\nX-Aspen-Scope: observe:metrics-scrape\r\nX-Aspen-Expires-Ms: 25000\r\n",
    )
    .await;
    assert!(authorized.starts_with("HTTP/1.1 200 OK"));
    assert!(authorized.contains(molten_node_host::observability::OPENMETRICS_CONTENT_TYPE));
    assert!(authorized.contains("aspen_observability_cardinality_overflow_total"));
    assert!(authorized.contains("[REDACTED]"));
    assert!(!authorized.contains("live-root-bearer-secret-999"));
    assert!(authorized.ends_with("# EOF\n"));
    server.await.expect("metrics HTTP server task exited cleanly");
}

#[test]
fn live_otlp_outage_non_blocking_drop_accounting_and_cross_node_causal_correlation() {
    type Span = molten_node_host::observability::OtlpSpanRecord;
    type Outcome = molten_node_host::observability::OtlpEnqueueOutcome;
    type Incarnation = molten_dataspace_core::journal::ActorIncarnation;
    type TurnCause = molten_dataspace_core::journal::RuntimeTurnCause;

    let secret_ucan = "ucan:live-root-bearer-secret-999";
    let exporter = molten_node_host::observability::NonBlockingOtlpExporter::new(
        2,
        molten_core::fabric_observability::RedactionPolicy::strict_default(),
    );
    let parent_ref = molten_dataspace_core::journal::CausalParentRef::from_bytes([0x5a; 32]).expect("causal parent");
    let node_a_cause = TurnCause::external("node-a-ingress")
        .with_causal_index(Some(Incarnation::new("actor:orders/a", 1).expect("inc")), Some(parent_ref))
        .expect("node a cause");
    let node_b_cause = TurnCause::external("node-b-hop")
        .with_causal_index(Some(Incarnation::new("actor:orders/b", 2).expect("inc")), Some(parent_ref))
        .expect("node b cause");

    let make_span = |span_name: &str, node_id: &str, cause, timestamp_ms, attributes| {
        Span::from_turn_cause(molten_node_host::observability::TurnCauseSpanInput {
            span_name: span_name.to_string(),
            node_id: node_id.to_string(),
            actor: "actor:orders".to_string(),
            cause,
            timestamp_ms,
            attributes,
        })
    };
    assert_eq!(
        exporter.enqueue(make_span("hop-a", "node-alpha", &node_a_cause, 1_000, vec![(
            "authorization".to_string(),
            secret_ucan.to_string()
        )])),
        Outcome::Enqueued
    );
    assert_eq!(
        exporter.enqueue(make_span("hop-b", "node-beta", &node_b_cause, 1_010, vec![(
            "private_key".to_string(),
            "-----BEGIN PRIVATE KEY-----raw".to_string()
        )])),
        Outcome::Enqueued
    );
    assert_eq!(
        exporter.enqueue(make_span("hop-c", "node-gamma", &node_b_cause, 1_020, vec![])),
        Outcome::EnqueuedAfterDroppingOldest
    );

    let healthy_sink = molten_node_host::observability::InMemoryOtlpSink::default();
    let flushed = exporter.flush_once(&healthy_sink, 8);
    assert_eq!(flushed.exported, 2);
    let spans = healthy_sink.snapshot();
    assert_eq!(spans[0].causal_parent_ref, Some(parent_ref));
    assert_eq!(spans[1].causal_parent_ref, Some(parent_ref));
    assert_eq!(spans[0].w3c_traceparent, spans[1].w3c_traceparent);
    assert_eq!(spans[0].attributes[0].1, "[REDACTED]");

    let _ = exporter.enqueue(make_span("hop-outage", "node-delta", &node_b_cause, 2_000, vec![]));
    let unreachable = molten_node_host::observability::UnreachableOtlpSink {
        reason: "otlp collector down".to_string(),
    };
    let outage = exporter.flush_once(&unreachable, 8);
    assert_eq!(outage.exported, 0);
    assert_eq!(outage.dropped_unreachable, 1);
    let acc = exporter.accounting();
    assert_eq!(acc.dropped_queue_full, 1);
    assert_eq!(acc.dropped_collector_unreachable, 1);
    assert_eq!(acc.exported_total, 2);
}

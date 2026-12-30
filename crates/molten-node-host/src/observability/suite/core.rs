use super::*;

fn sample_snapshot() -> NodeMetricsSnapshot {
    NodeMetricsSnapshot {
        node_id: String::from("aspen1"),
        raft_term: 7,
        raft_commit_index: 420,
        raft_role: RaftRoleMetric::Leader,
        peers_healthy: 3,
        peers_total: 4,
        vault_reveals_total: 12,
        vault_denials_total: 2,
        actors_active: 9,
        schedules_active: 3,
        leases_active: 5,
        mandatory_kek_rotation_required: false,
    }
}

fn sample_policy() -> ScrapeAuthPolicy {
    let mut allowed_tokens = std::collections::BTreeSet::new();
    allowed_tokens.insert(String::from("prom-cap-01"));
    ScrapeAuthPolicy {
        required_scope: String::from(DEFAULT_METRICS_SCRAPE_SCOPE),
        allowed_tokens,
        revoked_tokens: std::collections::BTreeSet::new(),
    }
}

#[test]
fn prometheus_exposition_is_deterministic_bounded_and_capability_gated() {
    let snap = sample_snapshot();
    let mut policy = sample_policy();
    let cap = ScrapeCapability {
        token_id: String::from("prom-cap-01"),
        scope: String::from(DEFAULT_METRICS_SCRAPE_SCOPE),
        expires_at_ms: 50_000,
        revoked: false,
    };

    // Unauthenticated scrape fails closed.
    assert_eq!(render_prometheus_metrics(&snap, None, &policy, 10_000), Err(ScrapeAuthError::MissingCapability));

    // Unknown token fails closed.
    let mut wrong_token = cap.clone();
    wrong_token.token_id = String::from("prom-cap-rogue");
    assert_eq!(
        render_prometheus_metrics(&snap, Some(&wrong_token), &policy, 10_000),
        Err(ScrapeAuthError::UnauthorizedToken)
    );

    // Expired token fails closed.
    assert_eq!(
        render_prometheus_metrics(&snap, Some(&cap), &policy, 50_000),
        Err(ScrapeAuthError::ExpiredCapability)
    );

    // Wrong scope fails closed.
    let mut wrong_scope = cap.clone();
    wrong_scope.scope = String::from("cluster:write");
    assert_eq!(
        render_prometheus_metrics(&snap, Some(&wrong_scope), &policy, 10_000),
        Err(ScrapeAuthError::ScopeMismatch)
    );

    // Authorized scrape succeeds deterministically and fits within strict byte bound.
    let first = render_prometheus_metrics(&snap, Some(&cap), &policy, 10_000).expect("render 1");
    let second = render_prometheus_metrics(&snap, Some(&cap), &policy, 10_000).expect("render 2");
    assert_eq!(first, second);
    assert!(first.len() <= MAX_PROMETHEUS_EXPOSITION_BYTES);
    assert!(first.contains("aspen_raft_term{node=\"aspen1\"} 7"));
    assert!(first.contains("aspen_raft_commit_index{node=\"aspen1\"} 420"));
    assert!(first.contains("aspen_raft_role{node=\"aspen1\",role=\"leader\"} 1"));
    assert!(first.contains("aspen_vault_reveals_total{node=\"aspen1\"} 12"));
    assert!(first.contains("aspen_vault_denials_total{node=\"aspen1\"} 2"));
    assert!(first.contains("aspen_actors_active{node=\"aspen1\"} 9"));
    assert!(first.contains("aspen_schedules_active{node=\"aspen1\"} 3"));

    // Revoked token in policy fails closed.
    policy.revoked_tokens.insert(String::from("prom-cap-01"));
    assert_eq!(
        render_prometheus_metrics(&snap, Some(&cap), &policy, 10_000),
        Err(ScrapeAuthError::RevokedCapability)
    );
}

#[test]
fn buffered_telemetry_sink_formats_canonical_json_lines_and_bounds_ring() {
    let sink = BufferedTelemetrySink::new(2);
    for idx in 1..=3_u64 {
        let ev = TelemetryEvent::new(idx * 1_000, TelemetryLevel::Info, "node-host", "tick")
            .with_field("seq", idx.to_string())
            .with_field("msg", "hello \"world\"\nline2");
        sink.emit(&ev).expect("emit");
    }
    let lines = sink.snapshot();
    assert_eq!(lines.len(), 2);
    assert!(lines[0].contains("\"ts_ms\":2000"));
    assert!(lines[1].contains("\"ts_ms\":3000"));
    assert!(lines[1].contains("hello \\\"world\\\"\\nline2"));
}

#[test]
fn prometheus_exposition_renders_compute_agent_metrics_when_supplied() {
    let snap = sample_snapshot();
    let policy = sample_policy();
    let cap = ScrapeCapability {
        token_id: String::from("prom-cap-01"),
        scope: String::from(DEFAULT_METRICS_SCRAPE_SCOPE),
        expires_at_ms: 50_000,
        revoked: false,
    };
    let compute = crate::compute_agent::ComputeMetricsSnapshot {
        offers_published_total: 11,
        last_offer_revision: 11,
        pools_advertised: 4,
        views_advertised: 3,
        reservations_active: 2,
        reservations_reaped_total: 1,
    };
    let rendered = render_prometheus_metrics_with_compute(&snap, Some(&compute), Some(&cap), &policy, 10_000)
        .expect("render with compute");
    assert!(rendered.contains("aspen_compute_offers_published_total{node=\"aspen1\"} 11"));
    assert!(rendered.contains("aspen_compute_offer_revision{node=\"aspen1\"} 11"));
    assert!(rendered.contains("aspen_compute_pools_advertised{node=\"aspen1\"} 4"));
    assert!(rendered.contains("aspen_compute_reservations_active{node=\"aspen1\"} 2"));
    assert!(rendered.contains("aspen_compute_reservations_reaped_total{node=\"aspen1\"} 1"));
}

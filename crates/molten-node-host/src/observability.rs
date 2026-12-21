//! Structured JSON telemetry sink and capability-gated, bounded Prometheus text exposition
//! formatter for Aspen nodes.
//!
//! Zero external serialization dependencies: preserves the strict `molten-node-host` crate
//! boundary while guaranteeing deterministic output and fail-closed scrape authorization.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::io::Write as _;

/// Strict upper bound on rendered Prometheus exposition text (64 KiB).
pub const MAX_PROMETHEUS_EXPOSITION_BYTES: usize = 65_536;
/// Maximum number of JSON telemetry events retained in a [`BufferedTelemetrySink`].
pub const MAX_TELEMETRY_BUFFER_EVENTS: usize = 4_096;
/// Default required capability scope for Prometheus metrics scraping.
pub const DEFAULT_METRICS_SCRAPE_SCOPE: &str = "metrics:read";

/// Structured telemetry severity level.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TelemetryLevel {
    Info,
    Warn,
    Error,
}

impl TelemetryLevel {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }
}

/// Structured, deterministic telemetry event rendered as a single JSON line.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TelemetryEvent {
    pub timestamp_ms: u64,
    pub level: TelemetryLevel,
    pub component: String,
    pub event: String,
    pub fields: BTreeMap<String, String>,
}

impl TelemetryEvent {
    /// Create a structured telemetry event with deterministic field ordering.
    #[must_use]
    pub fn new(
        timestamp_ms: u64,
        level: TelemetryLevel,
        component: impl Into<String>,
        event: impl Into<String>,
    ) -> Self {
        Self {
            timestamp_ms,
            level,
            component: component.into(),
            event: event.into(),
            fields: BTreeMap::new(),
        }
    }

    /// Attach a key-value field to this telemetry event.
    #[must_use]
    pub fn with_field(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.fields.insert(key.into(), value.into());
        self
    }

    /// Format this event as a single-line canonical JSON object (no trailing newline).
    #[must_use]
    pub fn to_json_line(&self) -> String {
        let mut out = String::with_capacity(160);
        out.push_str("{\"ts_ms\":");
        let _ = write!(&mut out, "{}", self.timestamp_ms);
        out.push_str(",\"level\":\"");
        out.push_str(self.level.as_str());
        out.push_str("\",\"component\":\"");
        push_json_escaped(&mut out, &self.component);
        out.push_str("\",\"event\":\"");
        push_json_escaped(&mut out, &self.event);
        out.push_str("\",\"fields\":{");
        for (idx, (key, val)) in self.fields.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push('"');
            push_json_escaped(&mut out, key);
            out.push_str("\":\"");
            push_json_escaped(&mut out, val);
            out.push('"');
        }
        out.push_str("}}");
        out
    }
}

/// Sink for structured JSON telemetry events (replaces silent dropped logs).
pub trait TelemetrySink: Send + Sync {
    /// Emit one structured telemetry event.
    ///
    /// # Errors
    /// Returns an I/O error if writing to the underlying sink fails.
    fn emit(&self, event: &TelemetryEvent) -> std::io::Result<()>;
}

/// Production structured JSON-line telemetry sink writing explicitly to `stderr`.
#[derive(Clone, Copy, Debug, Default)]
pub struct StderrJsonSink;

impl TelemetrySink for StderrJsonSink {
    fn emit(&self, event: &TelemetryEvent) -> std::io::Result<()> {
        let line = event.to_json_line();
        let mut stderr = std::io::stderr().lock();
        stderr.write_all(line.as_bytes())?;
        stderr.write_all(b"\n")?;
        stderr.flush()
    }
}

/// Bounded in-memory JSON-line telemetry sink for deterministic testing and inspection.
#[derive(Debug)]
pub struct BufferedTelemetrySink {
    capacity: usize,
    lines: std::sync::Mutex<VecDeque<String>>,
}

impl Default for BufferedTelemetrySink {
    fn default() -> Self {
        Self::new(MAX_TELEMETRY_BUFFER_EVENTS)
    }
}

impl BufferedTelemetrySink {
    /// Construct a bounded telemetry buffer retaining at most `capacity` lines (clamped to
    /// `1..=MAX_TELEMETRY_BUFFER_EVENTS`).
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        let bounded = capacity.clamp(1, MAX_TELEMETRY_BUFFER_EVENTS);
        Self {
            capacity: bounded,
            lines: std::sync::Mutex::new(VecDeque::with_capacity(bounded.min(64))),
        }
    }

    /// Snapshot all currently buffered JSON telemetry lines in chronological order.
    #[must_use]
    pub fn snapshot(&self) -> Vec<String> {
        match self.lines.lock() {
            Ok(guard) => guard.iter().cloned().collect(),
            Err(_) => Vec::new(),
        }
    }
}

impl TelemetrySink for BufferedTelemetrySink {
    fn emit(&self, event: &TelemetryEvent) -> std::io::Result<()> {
        let line = event.to_json_line();
        let mut guard = self.lines.lock().map_err(|_| std::io::Error::other("telemetry sink lock poisoned"))?;
        while guard.len() >= self.capacity {
            let _evicted = guard.pop_front();
        }
        guard.push_back(line);
        Ok(())
    }
}

/// Consensus role reported in Prometheus observability metrics.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RaftRoleMetric {
    Leader,
    Follower,
    Candidate,
    Learner,
    Witness,
}

impl RaftRoleMetric {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Leader => "leader",
            Self::Follower => "follower",
            Self::Candidate => "candidate",
            Self::Learner => "learner",
            Self::Witness => "witness",
        }
    }
}

/// Point-in-time observability counters for one Aspen node.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NodeMetricsSnapshot {
    pub node_id: String,
    pub raft_term: u64,
    pub raft_commit_index: u64,
    pub raft_role: RaftRoleMetric,
    pub peers_healthy: u64,
    pub peers_total: u64,
    pub vault_reveals_total: u64,
    pub vault_denials_total: u64,
    pub actors_active: u64,
    pub schedules_active: u64,
    pub leases_active: u64,
    pub mandatory_kek_rotation_required: bool,
}

/// Capability credential presented by a Prometheus scraper.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScrapeCapability {
    pub token_id: String,
    pub scope: String,
    pub expires_at_ms: u64,
    pub revoked: bool,
}

/// Fail-closed authorization policy for Prometheus `/metrics` scrapes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScrapeAuthPolicy {
    pub required_scope: String,
    pub allowed_tokens: BTreeSet<String>,
    pub revoked_tokens: BTreeSet<String>,
}

impl Default for ScrapeAuthPolicy {
    fn default() -> Self {
        Self {
            required_scope: String::from(DEFAULT_METRICS_SCRAPE_SCOPE),
            allowed_tokens: BTreeSet::new(),
            revoked_tokens: BTreeSet::new(),
        }
    }
}

/// Typed denial returned by [`render_prometheus_metrics`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ScrapeAuthError {
    MissingCapability,
    UnauthorizedToken,
    RevokedCapability,
    ExpiredCapability,
    ScopeMismatch,
    InvalidNodeId,
    PayloadExceedsBound { actual: usize, max: usize },
}

impl core::fmt::Display for ScrapeAuthError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::MissingCapability => f.write_str("metrics scrape requires an authenticated capability"),
            Self::UnauthorizedToken => f.write_str("metrics scrape capability token is not authorized"),
            Self::RevokedCapability => f.write_str("metrics scrape capability has been revoked"),
            Self::ExpiredCapability => f.write_str("metrics scrape capability has expired"),
            Self::ScopeMismatch => f.write_str("metrics scrape capability scope does not authorize metrics:read"),
            Self::InvalidNodeId => f.write_str("metrics snapshot node_id must not be empty"),
            Self::PayloadExceedsBound { actual, max } => {
                write!(f, "prometheus exposition size {actual} exceeds {max}-byte bound")
            }
        }
    }
}

impl core::error::Error for ScrapeAuthError {}

/// Render bounded, deterministic Prometheus 0.0.4 text exposition for `snapshot`, strictly
/// enforcing fail-closed capability authorization before emitting any metric.
///
/// # Errors
/// Returns [`ScrapeAuthError`] if `capability` is missing, unknown, revoked, expired, wrong-scope,
/// or if rendered output would exceed [`MAX_PROMETHEUS_EXPOSITION_BYTES`].
pub fn render_prometheus_metrics(
    snapshot: &NodeMetricsSnapshot,
    capability: Option<&ScrapeCapability>,
    policy: &ScrapeAuthPolicy,
    now_ms: u64,
) -> core::result::Result<String, ScrapeAuthError> {
    render_prometheus_metrics_with_compute(snapshot, None, capability, policy, now_ms)
}

/// Render bounded, deterministic Prometheus 0.0.4 text exposition for `snapshot` plus optional
/// live compute-capacity agent metrics, strictly enforcing fail-closed capability authorization.
///
/// # Errors
/// Returns [`ScrapeAuthError`] if `capability` is missing, unknown, revoked, expired, wrong-scope,
/// or if rendered output would exceed [`MAX_PROMETHEUS_EXPOSITION_BYTES`].
pub fn render_prometheus_metrics_with_compute(
    snapshot: &NodeMetricsSnapshot,
    compute: Option<&crate::compute_agent::ComputeMetricsSnapshot>,
    capability: Option<&ScrapeCapability>,
    policy: &ScrapeAuthPolicy,
    now_ms: u64,
) -> core::result::Result<String, ScrapeAuthError> {
    let cap = capability.ok_or(ScrapeAuthError::MissingCapability)?;
    if cap.token_id.is_empty() || !policy.allowed_tokens.contains(&cap.token_id) {
        return Err(ScrapeAuthError::UnauthorizedToken);
    }
    if cap.revoked || policy.revoked_tokens.contains(&cap.token_id) {
        return Err(ScrapeAuthError::RevokedCapability);
    }
    if now_ms >= cap.expires_at_ms {
        return Err(ScrapeAuthError::ExpiredCapability);
    }
    if cap.scope != policy.required_scope {
        return Err(ScrapeAuthError::ScopeMismatch);
    }
    if snapshot.node_id.is_empty() {
        return Err(ScrapeAuthError::InvalidNodeId);
    }

    let node_label = escape_prom_label(&snapshot.node_id);
    let mut out = String::with_capacity(1_024);

    let _ = writeln!(&mut out, "# HELP aspen_raft_term Current Raft consensus term.");
    let _ = writeln!(&mut out, "# TYPE aspen_raft_term gauge");
    let _ = writeln!(&mut out, "aspen_raft_term{{node=\"{node_label}\"}} {}", snapshot.raft_term);

    let _ = writeln!(&mut out, "# HELP aspen_raft_commit_index Highest committed Raft log index.");
    let _ = writeln!(&mut out, "# TYPE aspen_raft_commit_index counter");
    let _ = writeln!(&mut out, "aspen_raft_commit_index{{node=\"{node_label}\"}} {}", snapshot.raft_commit_index);

    let _ = writeln!(&mut out, "# HELP aspen_raft_role Active Raft role indicator (1 for active role).");
    let _ = writeln!(&mut out, "# TYPE aspen_raft_role gauge");
    let _ = writeln!(&mut out, "aspen_raft_role{{node=\"{node_label}\",role=\"{}\"}} 1", snapshot.raft_role.as_str());

    let _ = writeln!(&mut out, "# HELP aspen_peers_healthy Number of healthy cluster peers.");
    let _ = writeln!(&mut out, "# TYPE aspen_peers_healthy gauge");
    let _ = writeln!(&mut out, "aspen_peers_healthy{{node=\"{node_label}\"}} {}", snapshot.peers_healthy);

    let _ = writeln!(&mut out, "# HELP aspen_peers_total Total configured cluster peers.");
    let _ = writeln!(&mut out, "# TYPE aspen_peers_total gauge");
    let _ = writeln!(&mut out, "aspen_peers_total{{node=\"{node_label}\"}} {}", snapshot.peers_total);

    let _ = writeln!(&mut out, "# HELP aspen_vault_reveals_total Total authorized vault secret reveals.");
    let _ = writeln!(&mut out, "# TYPE aspen_vault_reveals_total counter");
    let _ = writeln!(&mut out, "aspen_vault_reveals_total{{node=\"{node_label}\"}} {}", snapshot.vault_reveals_total);

    let _ = writeln!(&mut out, "# HELP aspen_vault_denials_total Total denied vault secret access attempts.");
    let _ = writeln!(&mut out, "# TYPE aspen_vault_denials_total counter");
    let _ = writeln!(&mut out, "aspen_vault_denials_total{{node=\"{node_label}\"}} {}", snapshot.vault_denials_total);

    let _ = writeln!(
        &mut out,
        "# HELP aspen_vault_kek_rotation_required 1 if post-break-glass KEK rotation is mandatory."
    );
    let _ = writeln!(&mut out, "# TYPE aspen_vault_kek_rotation_required gauge");
    let _ = writeln!(
        &mut out,
        "aspen_vault_kek_rotation_required{{node=\"{node_label}\"}} {}",
        u8::from(snapshot.mandatory_kek_rotation_required)
    );

    let _ = writeln!(&mut out, "# HELP aspen_actors_active Number of active hosted actors.");
    let _ = writeln!(&mut out, "# TYPE aspen_actors_active gauge");
    let _ = writeln!(&mut out, "aspen_actors_active{{node=\"{node_label}\"}} {}", snapshot.actors_active);

    let _ = writeln!(&mut out, "# HELP aspen_schedules_active Number of active schedules.");
    let _ = writeln!(&mut out, "# TYPE aspen_schedules_active gauge");
    let _ = writeln!(&mut out, "aspen_schedules_active{{node=\"{node_label}\"}} {}", snapshot.schedules_active);

    let _ = writeln!(&mut out, "# HELP aspen_leases_active Number of active leases.");
    let _ = writeln!(&mut out, "# TYPE aspen_leases_active gauge");
    let _ = writeln!(&mut out, "aspen_leases_active{{node=\"{node_label}\"}} {}", snapshot.leases_active);

    if let Some(compute_metrics) = compute {
        let _ =
            writeln!(&mut out, "# HELP aspen_compute_offers_published_total Total periodic compute offers published.");
        let _ = writeln!(&mut out, "# TYPE aspen_compute_offers_published_total counter");
        let _ = writeln!(
            &mut out,
            "aspen_compute_offers_published_total{{node=\"{node_label}\"}} {}",
            compute_metrics.offers_published_total
        );

        let _ = writeln!(&mut out, "# HELP aspen_compute_offer_revision Latest published compute offer revision.");
        let _ = writeln!(&mut out, "# TYPE aspen_compute_offer_revision gauge");
        let _ = writeln!(
            &mut out,
            "aspen_compute_offer_revision{{node=\"{node_label}\"}} {}",
            compute_metrics.last_offer_revision
        );

        let _ =
            writeln!(&mut out, "# HELP aspen_compute_pools_advertised Number of advertised hardware compute pools.");
        let _ = writeln!(&mut out, "# TYPE aspen_compute_pools_advertised gauge");
        let _ = writeln!(
            &mut out,
            "aspen_compute_pools_advertised{{node=\"{node_label}\"}} {}",
            compute_metrics.pools_advertised
        );

        let _ =
            writeln!(&mut out, "# HELP aspen_compute_reservations_active Active compute reservations held by node.");
        let _ = writeln!(&mut out, "# TYPE aspen_compute_reservations_active gauge");
        let _ = writeln!(
            &mut out,
            "aspen_compute_reservations_active{{node=\"{node_label}\"}} {}",
            compute_metrics.reservations_active
        );

        let _ = writeln!(
            &mut out,
            "# HELP aspen_compute_reservations_reaped_total Total expired compute reservations reaped."
        );
        let _ = writeln!(&mut out, "# TYPE aspen_compute_reservations_reaped_total counter");
        let _ = writeln!(
            &mut out,
            "aspen_compute_reservations_reaped_total{{node=\"{node_label}\"}} {}",
            compute_metrics.reservations_reaped_total
        );
    }

    if out.len() > MAX_PROMETHEUS_EXPOSITION_BYTES {
        return Err(ScrapeAuthError::PayloadExceedsBound {
            actual: out.len(),
            max: MAX_PROMETHEUS_EXPOSITION_BYTES,
        });
    }
    Ok(out)
}

fn escape_prom_label(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

fn push_json_escaped(out: &mut String, raw: &str) {
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            other => out.push(other),
        }
    }
}

#[cfg(test)]
mod tests {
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
        let mut allowed_tokens = BTreeSet::new();
        allowed_tokens.insert(String::from("prom-cap-01"));
        ScrapeAuthPolicy {
            required_scope: String::from(DEFAULT_METRICS_SCRAPE_SCOPE),
            allowed_tokens,
            revoked_tokens: BTreeSet::new(),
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
}

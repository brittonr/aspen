//! Capability-gated, bounded Prometheus 0.0.4 text exposition formatter for Aspen nodes.

/// Consensus role reported in Prometheus observability metrics.
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[octet::sealed_enum]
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
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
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
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub struct ScrapeCapability {
    pub token_id: String,
    pub scope: String,
    pub expires_at_ms: u64,
    pub revoked: bool,
}

/// Fail-closed authorization policy for Prometheus `/metrics` scrapes.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub struct ScrapeAuthPolicy {
    pub required_scope: String,
    pub allowed_tokens: std::collections::BTreeSet<String>,
    pub revoked_tokens: std::collections::BTreeSet<String>,
}

impl Default for ScrapeAuthPolicy {
    fn default() -> Self {
        Self {
            required_scope: String::from(super::DEFAULT_METRICS_SCRAPE_SCOPE),
            allowed_tokens: std::collections::BTreeSet::new(),
            revoked_tokens: std::collections::BTreeSet::new(),
        }
    }
}

/// Typed denial returned by [`render_prometheus_metrics`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[octet::sealed_enum]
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

    let mut writer = PromWriter::new(escape_prom_label(&snapshot.node_id));
    writer.push("aspen_raft_term", "Current Raft consensus term.", "gauge", snapshot.raft_term);
    writer.push(
        "aspen_raft_commit_index",
        "Highest committed Raft log index.",
        "counter",
        snapshot.raft_commit_index,
    );
    writer.push_role(snapshot.raft_role.as_str());
    writer.push("aspen_peers_healthy", "Number of healthy cluster peers.", "gauge", snapshot.peers_healthy);
    writer.push("aspen_peers_total", "Total configured cluster peers.", "gauge", snapshot.peers_total);
    writer.push(
        "aspen_vault_reveals_total",
        "Total authorized vault secret reveals.",
        "counter",
        snapshot.vault_reveals_total,
    );
    writer.push(
        "aspen_vault_denials_total",
        "Total denied vault secret access attempts.",
        "counter",
        snapshot.vault_denials_total,
    );
    writer.push(
        "aspen_vault_kek_rotation_required",
        "1 if post-break-glass KEK rotation is mandatory.",
        "gauge",
        u64::from(snapshot.mandatory_kek_rotation_required),
    );
    writer.push("aspen_actors_active", "Number of active hosted actors.", "gauge", snapshot.actors_active);
    writer.push("aspen_schedules_active", "Number of active schedules.", "gauge", snapshot.schedules_active);
    writer.push("aspen_leases_active", "Number of active leases.", "gauge", snapshot.leases_active);

    if let Some(compute_metrics) = compute {
        writer.write_compute_metrics(compute_metrics);
    }

    let out = writer.out;
    if out.len() > super::MAX_PROMETHEUS_EXPOSITION_BYTES {
        return Err(ScrapeAuthError::PayloadExceedsBound {
            actual: out.len(),
            max: super::MAX_PROMETHEUS_EXPOSITION_BYTES,
        });
    }
    Ok(out)
}

struct PromWriter {
    out: String,
    node_label: String,
}

impl PromWriter {
    fn new(node_label: String) -> Self {
        Self {
            out: String::with_capacity(1_024),
            node_label,
        }
    }

    fn push(&mut self, name: &str, help: &str, kind: &str, value: u64) {
        self.out.push_str("# HELP ");
        self.out.push_str(name);
        self.out.push(' ');
        self.out.push_str(help);
        self.out.push_str("\n# TYPE ");
        self.out.push_str(name);
        self.out.push(' ');
        self.out.push_str(kind);
        self.out.push('\n');
        self.out.push_str(name);
        self.out.push_str("{node=\"");
        self.out.push_str(&self.node_label);
        self.out.push_str("\"} ");
        self.out.push_str(&value.to_string());
        self.out.push('\n');
    }

    fn push_role(&mut self, role: &str) {
        self.out.push_str("# HELP aspen_raft_role Active Raft role indicator (1 for active role).\n");
        self.out.push_str("# TYPE aspen_raft_role gauge\n");
        self.out.push_str("aspen_raft_role{node=\"");
        self.out.push_str(&self.node_label);
        self.out.push_str("\",role=\"");
        self.out.push_str(role);
        self.out.push_str("\"} 1\n");
    }

    fn write_compute_metrics(&mut self, compute_metrics: &crate::compute_agent::ComputeMetricsSnapshot) {
        self.push(
            "aspen_compute_offers_published_total",
            "Total periodic compute offers published.",
            "counter",
            compute_metrics.offers_published_total,
        );
        self.push(
            "aspen_compute_offer_revision",
            "Latest published compute offer revision.",
            "gauge",
            compute_metrics.last_offer_revision,
        );
        self.push(
            "aspen_compute_pools_advertised",
            "Number of advertised hardware compute pools.",
            "gauge",
            compute_metrics.pools_advertised,
        );
        self.push(
            "aspen_compute_reservations_active",
            "Active compute reservations held by node.",
            "gauge",
            compute_metrics.reservations_active,
        );
        self.push(
            "aspen_compute_reservations_reaped_total",
            "Total expired compute reservations reaped.",
            "counter",
            compute_metrics.reservations_reaped_total,
        );
    }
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

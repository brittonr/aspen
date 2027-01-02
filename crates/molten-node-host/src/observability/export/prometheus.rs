//! Capability-gated, bounded Prometheus 0.0.4 text exposition formatter for Aspen nodes.

/// Consensus role reported in Prometheus observability metrics.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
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
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MetricsSnapshot {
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
#[derive(Clone, Debug, Eq, PartialEq)]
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
    snapshot: &MetricsSnapshot,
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
    snapshot: &MetricsSnapshot,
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

    let mut writer = format::PromWriter::new(escape_prom_label(&snapshot.node_id));
    writer.write_snapshot_metrics(snapshot);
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
    debug_assert!(!out.is_empty());
    debug_assert!(out.len() <= super::MAX_PROMETHEUS_EXPOSITION_BYTES);
    Ok(out)
}

#[path = "format.rs"]
mod format;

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

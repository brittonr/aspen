//! Capability-gated, bounded Prometheus 0.0.4 text exposition formatter for Aspen nodes.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use super::DEFAULT_METRICS_SCRAPE_SCOPE;
use super::MAX_PROMETHEUS_EXPOSITION_BYTES;

/// Consensus role reported in Prometheus observability metrics.
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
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
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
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
        write_compute_metrics(&mut out, &node_label, compute_metrics);
    }

    if out.len() > MAX_PROMETHEUS_EXPOSITION_BYTES {
        return Err(ScrapeAuthError::PayloadExceedsBound {
            actual: out.len(),
            max: MAX_PROMETHEUS_EXPOSITION_BYTES,
        });
    }
    Ok(out)
}

fn write_compute_metrics(
    out: &mut String,
    node_label: &str,
    compute_metrics: &crate::compute_agent::ComputeMetricsSnapshot,
) {
    let _ = writeln!(out, "# HELP aspen_compute_offers_published_total Total periodic compute offers published.");
    let _ = writeln!(out, "# TYPE aspen_compute_offers_published_total counter");
    let _ = writeln!(
        out,
        "aspen_compute_offers_published_total{{node=\"{node_label}\"}} {}",
        compute_metrics.offers_published_total
    );

    let _ = writeln!(out, "# HELP aspen_compute_offer_revision Latest published compute offer revision.");
    let _ = writeln!(out, "# TYPE aspen_compute_offer_revision gauge");
    let _ =
        writeln!(out, "aspen_compute_offer_revision{{node=\"{node_label}\"}} {}", compute_metrics.last_offer_revision);

    let _ = writeln!(out, "# HELP aspen_compute_pools_advertised Number of advertised hardware compute pools.");
    let _ = writeln!(out, "# TYPE aspen_compute_pools_advertised gauge");
    let _ =
        writeln!(out, "aspen_compute_pools_advertised{{node=\"{node_label}\"}} {}", compute_metrics.pools_advertised);

    let _ = writeln!(out, "# HELP aspen_compute_reservations_active Active compute reservations held by node.");
    let _ = writeln!(out, "# TYPE aspen_compute_reservations_active gauge");
    let _ = writeln!(
        out,
        "aspen_compute_reservations_active{{node=\"{node_label}\"}} {}",
        compute_metrics.reservations_active
    );

    let _ = writeln!(out, "# HELP aspen_compute_reservations_reaped_total Total expired compute reservations reaped.");
    let _ = writeln!(out, "# TYPE aspen_compute_reservations_reaped_total counter");
    let _ = writeln!(
        out,
        "aspen_compute_reservations_reaped_total{{node=\"{node_label}\"}} {}",
        compute_metrics.reservations_reaped_total
    );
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

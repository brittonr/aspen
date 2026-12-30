//! Capability-gated OpenMetrics `/metrics` handler enforcing `observe:metrics-scrape`
//! authorization, pure [`CardinalityBudget`] label ceilings, and [`RedactionPolicy`]
//! zero-credential leakage.
// r[impl molten.fabric_observability.live_telemetry_and_causal_propagation]

/// Canonical capability scope required to scrape `/metrics`.
pub const OBSERVE_METRICS_SCRAPE_SCOPE: &str = "observe:metrics-scrape";
/// OpenMetrics 1.0 content-type header value.
pub const OPENMETRICS_CONTENT_TYPE: &str = "application/openmetrics-text; version=1.0.0; charset=utf-8";

/// One OpenMetrics sample candidate admitted through [`MetricsScrapeHandler`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenMetricsSample {
    pub metric_name: String,
    pub help: String,
    pub metric_type: &'static str,
    pub labels: Vec<(String, String)>,
    pub value: u64,
}

/// Authorized, bounded OpenMetrics `/metrics` scrape response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenMetricsScrapeResponse {
    pub content_type: &'static str,
    pub body: String,
    pub admitted_series: u32,
    pub overflow_count: u64,
    pub redacted_labels: u32,
}

/// Fail-closed error returned by [`MetricsScrapeHandler`] or bind-address validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetricsHandlerError {
    Auth(super::ScrapeAuthError),
    WildcardBindForbidden(std::net::SocketAddr),
    ZeroPortForbidden(std::net::SocketAddr),
    Cardinality(molten_core::fabric_observability::CardinalityIssue),
    Leakage(molten_core::fabric_observability::RedactionIssue),
    PayloadExceedsBound { actual: usize, max: usize },
}

impl core::fmt::Display for MetricsHandlerError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Auth(err) => write!(f, "metrics scrape authorization failed: {err}"),
            Self::WildcardBindForbidden(addr) => {
                write!(f, "wildcard metrics bind address `{addr}` is forbidden; bind an explicit unicast IP")
            }
            Self::ZeroPortForbidden(addr) => {
                write!(f, "ephemeral port 0 in metrics bind address `{addr}` is forbidden")
            }
            Self::Cardinality(issue) => write!(f, "metrics cardinality validation failed: {issue:?}"),
            Self::Leakage(issue) => write!(f, "metrics zero-leakage verification failed: {issue:?}"),
            Self::PayloadExceedsBound { actual, max } => {
                write!(f, "openmetrics payload size {actual} exceeds {max}-byte bound")
            }
        }
    }
}

impl core::error::Error for MetricsHandlerError {}

impl From<super::ScrapeAuthError> for MetricsHandlerError {
    fn from(error: super::ScrapeAuthError) -> Self {
        Self::Auth(error)
    }
}

/// Validate that a metrics or telemetry listener address is an explicit unicast IP with a non-zero
/// port (never wildcard `0.0.0.0` or `::`).
///
/// # Errors
/// Returns [`MetricsHandlerError::WildcardBindForbidden`] or
/// [`MetricsHandlerError::ZeroPortForbidden`] fail-closed.
// r[impl molten.fabric_observability.live_telemetry_and_causal_propagation]
pub fn validate_unicast_bind_addr(addr: std::net::SocketAddr) -> Result<std::net::SocketAddr, MetricsHandlerError> {
    if addr.ip().is_unspecified() {
        return Err(MetricsHandlerError::WildcardBindForbidden(addr));
    }
    if addr.port() == 0 {
        return Err(MetricsHandlerError::ZeroPortForbidden(addr));
    }
    Ok(addr)
}

/// Capability-gated OpenMetrics `/metrics` handler enforcing `observe:metrics-scrape`,
/// [`CardinalityBudget`], and [`RedactionPolicy`] zero-credential leakage.
// r[impl molten.fabric_observability.live_telemetry_and_causal_propagation]
#[derive(Debug, Clone)]
pub struct MetricsScrapeHandler {
    bind_addr: std::net::SocketAddr,
    policy: super::ScrapeAuthPolicy,
    budget: molten_core::fabric_observability::CardinalityBudget,
    redaction: molten_core::fabric_observability::RedactionPolicy,
}

impl MetricsScrapeHandler {
    /// Construct a new `/metrics` handler bound to an explicit unicast `bind_addr`, requiring
    /// [`OBSERVE_METRICS_SCRAPE_SCOPE`].
    ///
    /// # Errors
    /// Returns [`MetricsHandlerError`] if `bind_addr` is wildcard or port 0.
    pub fn new(
        bind_addr: std::net::SocketAddr,
        mut policy: super::ScrapeAuthPolicy,
        budget: molten_core::fabric_observability::CardinalityBudget,
        redaction: molten_core::fabric_observability::RedactionPolicy,
    ) -> Result<Self, MetricsHandlerError> {
        let bind_addr = validate_unicast_bind_addr(bind_addr)?;
        policy.required_scope = String::from(OBSERVE_METRICS_SCRAPE_SCOPE);
        Ok(Self {
            bind_addr,
            policy,
            budget,
            redaction,
        })
    }

    #[must_use]
    pub const fn bind_addr(&self) -> std::net::SocketAddr {
        self.bind_addr
    }

    #[must_use]
    pub const fn budget(&self) -> &molten_core::fabric_observability::CardinalityBudget {
        &self.budget
    }

    #[must_use]
    pub const fn policy(&self) -> &super::ScrapeAuthPolicy {
        &self.policy
    }

    pub fn revoke_token(&mut self, token_id: impl Into<String>) {
        self.policy.revoked_tokens.insert(token_id.into());
    }

    /// Authorize `capability` and render `samples` into bounded OpenMetrics text, enforcing
    /// [`CardinalityBudget`] and [`RedactionPolicy`] zero-leakage checks.
    ///
    /// # Errors
    /// Returns [`MetricsHandlerError`] fail-closed on missing/unauthorized/expired/revoked/wrong
    /// scope capability, invalid labels, secret leakage, or payload size overflow.
    pub fn handle_scrape(
        &mut self,
        samples: &[OpenMetricsSample],
        capability: Option<&super::ScrapeCapability>,
        now_ms: u64,
        forbidden_raw_secrets: &[&[u8]],
    ) -> Result<OpenMetricsScrapeResponse, MetricsHandlerError> {
        verify_scrape_capability(capability, &self.policy, now_ms)?;
        let mut redacted_labels = 0_u32;
        let mut admitted_rows = Vec::with_capacity(samples.len());
        let mut overflow_buckets: std::collections::BTreeMap<Vec<(String, String)>, u64> =
            std::collections::BTreeMap::new();

        for sample in samples {
            let mut scrubbed_labels = Vec::with_capacity(sample.labels.len());
            for (name, value) in &sample.labels {
                let scrubbed = self.redaction.redact_field(name, value);
                if scrubbed.is_redacted {
                    redacted_labels = redacted_labels.saturating_add(1);
                }
                scrubbed_labels.push((name.clone(), scrubbed.value));
            }
            let verify_pairs: Vec<(&str, &str)> =
                scrubbed_labels.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            self.redaction
                .verify_zero_leakage(&verify_pairs, forbidden_raw_secrets)
                .map_err(MetricsHandlerError::Leakage)?;
            match self.budget.admit(&sample.metric_name, &verify_pairs).map_err(MetricsHandlerError::Cardinality)? {
                molten_core::fabric_observability::CardinalityDecision::Admitted { series_key, .. } => {
                    admitted_rows.push((
                        series_key.metric_name,
                        sample.help.clone(),
                        sample.metric_type,
                        series_key.labels,
                        sample.value,
                    ));
                }
                molten_core::fabric_observability::CardinalityDecision::FoldedToOverflow {
                    overflow_series_key,
                    ..
                } => {
                    let count = overflow_buckets.entry(overflow_series_key.labels).or_insert(0);
                    *count = count.saturating_add(1);
                }
            }
        }

        let body = render_openmetrics_body(&admitted_rows, &overflow_buckets)?;
        if !forbidden_raw_secrets.is_empty() {
            self.redaction
                .verify_zero_leakage(&[("openmetrics_body", body.as_str())], forbidden_raw_secrets)
                .map_err(MetricsHandlerError::Leakage)?;
        }
        Ok(OpenMetricsScrapeResponse {
            content_type: OPENMETRICS_CONTENT_TYPE,
            body,
            admitted_series: self.budget.active_series_count(),
            overflow_count: self.budget.overflow_count(),
            redacted_labels,
        })
    }

    /// Render a [`NodeMetricsSnapshot`] plus extra samples (e.g., Iroh registries) through the
    /// authenticated handler.
    ///
    /// # Errors
    /// Returns [`MetricsHandlerError`] fail-closed if authorization or validation fails.
    pub fn handle_node_snapshot_scrape(
        &mut self,
        snapshot: &super::NodeMetricsSnapshot,
        extra_samples: &[OpenMetricsSample],
        capability: Option<&super::ScrapeCapability>,
        now_ms: u64,
        forbidden_raw_secrets: &[&[u8]],
    ) -> Result<OpenMetricsScrapeResponse, MetricsHandlerError> {
        if snapshot.node_id.is_empty() {
            return Err(MetricsHandlerError::Auth(super::ScrapeAuthError::InvalidNodeId));
        }
        let node = (String::from("node"), snapshot.node_id.clone());
        let mut combined = vec![
            OpenMetricsSample {
                metric_name: String::from("aspen_raft_term"),
                help: String::from("Current Raft consensus term."),
                metric_type: "gauge",
                labels: vec![node.clone()],
                value: snapshot.raft_term,
            },
            OpenMetricsSample {
                metric_name: String::from("aspen_raft_commit_index"),
                help: String::from("Highest committed Raft log index."),
                metric_type: "counter",
                labels: vec![node.clone()],
                value: snapshot.raft_commit_index,
            },
            OpenMetricsSample {
                metric_name: String::from("aspen_peers_healthy"),
                help: String::from("Healthy cluster peers."),
                metric_type: "gauge",
                labels: vec![node.clone()],
                value: snapshot.peers_healthy,
            },
            OpenMetricsSample {
                metric_name: String::from("aspen_actors_active"),
                help: String::from("Active hosted actors."),
                metric_type: "gauge",
                labels: vec![node],
                value: snapshot.actors_active,
            },
        ];
        combined.extend_from_slice(extra_samples);
        self.handle_scrape(&combined, capability, now_ms, forbidden_raw_secrets)
    }
}

fn verify_scrape_capability(
    capability: Option<&super::ScrapeCapability>,
    policy: &super::ScrapeAuthPolicy,
    now_ms: u64,
) -> Result<(), super::ScrapeAuthError> {
    let cap = capability.ok_or(super::ScrapeAuthError::MissingCapability)?;
    if cap.token_id.is_empty() || !policy.allowed_tokens.contains(&cap.token_id) {
        return Err(super::ScrapeAuthError::UnauthorizedToken);
    }
    if cap.revoked || policy.revoked_tokens.contains(&cap.token_id) {
        return Err(super::ScrapeAuthError::RevokedCapability);
    }
    if now_ms >= cap.expires_at_ms {
        return Err(super::ScrapeAuthError::ExpiredCapability);
    }
    if cap.scope != policy.required_scope {
        return Err(super::ScrapeAuthError::ScopeMismatch);
    }
    Ok(())
}

type AdmittedRow = (String, String, &'static str, Vec<(String, String)>, u64);

fn render_openmetrics_body(
    admitted: &[AdmittedRow],
    overflow_buckets: &std::collections::BTreeMap<Vec<(String, String)>, u64>,
) -> Result<String, MetricsHandlerError> {
    let mut out = String::with_capacity(512);
    let mut declared = std::collections::BTreeSet::new();
    for (metric_name, help, metric_type, labels, value) in admitted {
        if declared.insert(metric_name.as_str()) {
            out.push_str("# HELP ");
            out.push_str(metric_name);
            out.push(' ');
            out.push_str(help);
            out.push_str("\n# TYPE ");
            out.push_str(metric_name);
            out.push(' ');
            out.push_str(metric_type);
            out.push('\n');
        }
        out.push_str(&format_labeled_sample(metric_name, labels, *value));
    }
    if !overflow_buckets.is_empty() {
        out.push_str("# HELP ");
        out.push_str(molten_core::fabric_observability::OVERFLOW_SERIES_METRIC);
        out.push_str(" Folded high-cardinality telemetry series count.\n# TYPE ");
        out.push_str(molten_core::fabric_observability::OVERFLOW_SERIES_METRIC);
        out.push_str(" counter\n");
        for (labels, count) in overflow_buckets {
            out.push_str(&format_labeled_sample(
                molten_core::fabric_observability::OVERFLOW_SERIES_METRIC,
                labels,
                *count,
            ));
        }
    }
    out.push_str("# EOF\n");
    if out.len() > super::MAX_PROMETHEUS_EXPOSITION_BYTES {
        return Err(MetricsHandlerError::PayloadExceedsBound {
            actual: out.len(),
            max: super::MAX_PROMETHEUS_EXPOSITION_BYTES,
        });
    }
    Ok(out)
}

fn format_labeled_sample(metric_name: &str, labels: &[(String, String)], value: u64) -> String {
    let mut out = String::with_capacity(metric_name.len().saturating_add(64));
    out.push_str(metric_name);
    if !labels.is_empty() {
        out.push('{');
        for (idx, (key, val)) in labels.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push_str(key);
            out.push_str("=\"");
            for ch in val.chars() {
                match ch {
                    '\\' => out.push_str("\\\\"),
                    '"' => out.push_str("\\\""),
                    '\n' => out.push_str("\\n"),
                    other => out.push(other),
                }
            }
            out.push('"');
        }
        out.push('}');
    }
    out.push(' ');
    out.push_str(&value.to_string());
    out.push('\n');
    out
}

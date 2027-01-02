//! OpenMetrics 1.0 exposition rendering and capability verification helpers for
//! [`super::MetricsScrapeHandler`].

pub(super) type AdmittedRow = (String, String, &'static str, Vec<(String, String)>, u64);

pub(super) fn verify_scrape_capability(
    capability: Option<&crate::observability::ScrapeCapability>,
    policy: &crate::observability::ScrapeAuthPolicy,
    now_ms: u64,
) -> Result<(), crate::observability::ScrapeAuthError> {
    let cap = capability.ok_or(crate::observability::ScrapeAuthError::MissingCapability)?;
    if cap.token_id.is_empty() || !policy.allowed_tokens.contains(&cap.token_id) {
        return Err(crate::observability::ScrapeAuthError::UnauthorizedToken);
    }
    if cap.revoked || policy.revoked_tokens.contains(&cap.token_id) {
        return Err(crate::observability::ScrapeAuthError::RevokedCapability);
    }
    if now_ms >= cap.expires_at_ms {
        return Err(crate::observability::ScrapeAuthError::ExpiredCapability);
    }
    if cap.scope != policy.required_scope {
        return Err(crate::observability::ScrapeAuthError::ScopeMismatch);
    }
    Ok(())
}

pub(super) fn render_openmetrics_body(
    admitted: &[AdmittedRow],
    overflow_buckets: &std::collections::BTreeMap<Vec<(String, String)>, u64>,
) -> Result<String, super::MetricsHandlerError> {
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
    if out.len() > crate::observability::MAX_PROMETHEUS_EXPOSITION_BYTES {
        return Err(super::MetricsHandlerError::PayloadExceedsBound {
            actual: out.len(),
            max: crate::observability::MAX_PROMETHEUS_EXPOSITION_BYTES,
        });
    }
    debug_assert!(out.ends_with("# EOF\n"));
    debug_assert!(out.len() <= crate::observability::MAX_PROMETHEUS_EXPOSITION_BYTES);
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
    debug_assert!(out.starts_with(metric_name));
    debug_assert!(out.ends_with('\n'));
    out
}

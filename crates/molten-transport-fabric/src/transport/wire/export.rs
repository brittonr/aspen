use std::fmt::Write;

use super::*;

pub(super) fn render_openmetrics(
    input: &MetricsSnapshotInput,
    diagnostics: &mut impl DiagnosticSink,
) -> molten_node_host::error::Result<String> {
    let mut output = String::new();
    let mut names = std::collections::BTreeSet::new();
    for sample in &input.samples {
        validate_metric_sample(sample, diagnostics)?;
        names.insert(sample.name.as_str());
        output.push_str("# TYPE ");
        output.push_str(&sample.name);
        output.push(' ');
        output.push_str(&sample.kind);
        output.push('\n');
        output.push_str(&sample.name);
        if !sample.labels.is_empty() {
            output.push('{');
            for (index, (key, value)) in sample.labels.iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                output.push_str(key);
                output.push_str("=\"");
                output.push_str(value);
                output.push('"');
            }
            output.push('}');
        }
        output.push(' ');
        write!(output, "{}", sample.value).map_err(|error| {
            molten_node_host::error::Failure::invalid_harness(format!("format openmetrics sample failed: {error}"))
        })?;
        output.push('\n');
    }
    if names.is_empty() {
        push_diagnostic(diagnostics, "metrics snapshot requires at least one sample")?;
    }
    debug_assert_eq!(names.is_empty(), input.samples.is_empty());
    debug_assert!(names.len() <= input.samples.len());
    Ok(output)
}

pub(super) fn validate_metric_sample(
    sample: &MetricSample,
    diagnostics: &mut impl DiagnosticSink,
) -> molten_node_host::error::Result<()> {
    validate_bounded_text(
        &sample.name,
        molten_preserves_shell::FieldLabel("metric name"),
        MAX_METRIC_NAME_BYTES,
        diagnostics,
    )?;
    if !sample.name.bytes().all(is_metric_name_byte) {
        push_diagnostic(diagnostics, "metric name contains unsupported characters")?;
    }
    validate_status(
        &sample.kind,
        &["counter", "gauge", "histogram"],
        molten_preserves_shell::FieldLabel("metric kind"),
    )?;
    validate_bounded_value_count(BoundedCount {
        actual: sample.labels.len(),
        max_items: MAX_METRIC_LABELS,
        label: "metric label",
    })?;
    for (key, value) in &sample.labels {
        validate_bounded_text(
            key,
            molten_preserves_shell::FieldLabel("metric label key"),
            MAX_METRIC_LABEL_BYTES,
            diagnostics,
        )?;
        validate_bounded_text(
            value,
            molten_preserves_shell::FieldLabel("metric label value"),
            MAX_METRIC_LABEL_BYTES,
            diagnostics,
        )?;
        if label_leaks_sensitive_value(LabelPair { key, value }) {
            push_diagnostic(diagnostics, format!("metric label {key} leaks sensitive or high-cardinality data"))?;
        }
    }
    debug_assert!(sample.labels.len() <= MAX_METRIC_LABELS);
    debug_assert!(!sample.kind.is_empty());
    Ok(())
}

pub(super) fn is_metric_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b':')
}

pub(super) struct LabelPair<'a> {
    pub key: &'a str,
    pub value: &'a str,
}

pub(super) fn label_leaks_sensitive_value(pair: LabelPair<'_>) -> bool {
    let key_lower = pair.key.to_ascii_lowercase();
    let value_lower = pair.value.to_ascii_lowercase();
    key_lower.contains("secret")
        || key_lower.contains("ticket")
        || key_lower.contains("path")
        || key_lower.contains("peer_id")
        || value_lower.contains("secret")
        || value_lower.contains("ticket")
        || value_lower.starts_with("/home/")
        || value_lower.starts_with("blake3:")
}

pub fn fixture_ref(label: &str) -> String {
    molten_preserves_shell::content_ref_from_bytes(label.as_bytes())
}

pub fn default_limit_profile_ref() -> String {
    fixture_ref(DEFAULT_LIMIT_PROFILE)
}

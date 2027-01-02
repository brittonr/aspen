use super::*;

pub(super) fn collect_alpn_diagnostic(
    alpn: &str,
    diagnostics: &mut impl DiagnosticSink,
) -> molten_node_host::error::Result<()> {
    validate_bounded_text(alpn, molten_preserves_shell::FieldLabel("ALPN"), MAX_ALPN_BYTES, diagnostics)?;
    if alpn.bytes().all(is_alpn_byte) {
        Ok(())
    } else {
        push_diagnostic(diagnostics, "ALPN must use visible ASCII without spaces")
    }
}

pub(super) fn collect_handler_diagnostic(
    handler: &str,
    diagnostics: &mut impl DiagnosticSink,
) -> molten_node_host::error::Result<()> {
    validate_bounded_text(
        handler,
        molten_preserves_shell::FieldLabel("handler kind"),
        MAX_HANDLER_KIND_BYTES,
        diagnostics,
    )
}

pub(super) fn validate_interaction_kind(
    kind: &str,
    diagnostics: &mut impl DiagnosticSink,
) -> molten_node_host::error::Result<()> {
    if matches!(kind, "unary" | "server-streaming" | "client-streaming" | "bidirectional-streaming") {
        Ok(())
    } else {
        push_diagnostic(diagnostics, format!("unsupported service interaction kind {kind}"))
    }
}

pub(super) fn validate_path_kind(
    kind: &str,
    diagnostics: &mut impl DiagnosticSink,
) -> molten_node_host::error::Result<()> {
    if matches!(kind, "local" | "remote") {
        Ok(())
    } else {
        push_diagnostic(diagnostics, format!("unsupported service session path {kind}"))
    }
}

pub(super) struct BoundedCount<'a> {
    pub actual: usize,
    pub max_items: usize,
    pub label: &'a str,
}

pub(super) fn validate_status(
    value: &str,
    allowed: &[&str],
    label: molten_preserves_shell::FieldLabel<'_>,
) -> molten_node_host::error::Result<()> {
    if allowed.iter().any(|allowed| allowed == &value) {
        Ok(())
    } else {
        Err(molten_node_host::error::Failure::invalid_harness(format!("unsupported {} {value}", label.0)))
    }
}

pub(super) fn validate_port(
    value: Option<u64>,
    label: &str,
    diagnostics: &mut impl DiagnosticSink,
) -> molten_node_host::error::Result<()> {
    match value {
        Some(port) if (MIN_PORT_NUMBER..=MAX_PORT_NUMBER).contains(&port) => Ok(()),
        Some(port) => push_diagnostic(diagnostics, format!("{label} {port} outside valid port range")),
        None => push_diagnostic(diagnostics, format!("{label} is required")),
    }
}

pub(super) fn collect_required_optional_ref(
    value: Option<&str>,
    label: &str,
    diagnostics: &mut impl DiagnosticSink,
) -> molten_node_host::error::Result<()> {
    match value {
        Some(reference) => collect_ref_diagnostics(&[reference.to_string()], label, diagnostics),
        None => push_diagnostic(diagnostics, format!("{label} ref is required")),
    }
}

pub(super) fn collect_ref_diagnostics(
    refs: &[String],
    label: &str,
    diagnostics: &mut impl DiagnosticSink,
) -> molten_node_host::error::Result<()> {
    validate_bounded_value_count(BoundedCount {
        actual: refs.len(),
        max_items: MAX_REF_COUNT,
        label,
    })?;
    for reference in refs {
        if let Err(error) = molten_preserves_shell::validate_content_ref(reference) {
            push_diagnostic(diagnostics, format!("invalid {label} ref {reference}: {error}"))?;
        }
    }
    Ok(())
}

pub(super) fn validate_optional_ref(value: Option<&str>, label: &str) -> molten_node_host::error::Result<()> {
    if let Some(reference) = value {
        molten_preserves_shell::validate_content_ref(reference).map_err(|error| {
            molten_node_host::error::Failure::invalid_harness(format!("invalid {label} ref {reference}: {error}"))
        })?;
    }
    Ok(())
}

pub(super) fn validate_bounded_text(
    value: &str,
    label: molten_preserves_shell::FieldLabel<'_>,
    maximum: usize,
    diagnostics: &mut impl DiagnosticSink,
) -> molten_node_host::error::Result<()> {
    if value.trim().is_empty() {
        return push_diagnostic(diagnostics, format!("{} must not be empty", label.0));
    }
    if value.len() > maximum {
        return push_diagnostic(diagnostics, format!("{} length {} exceeds bound {maximum}", label.0, value.len()));
    }
    Ok(())
}

pub(super) fn validate_text(
    value: &str,
    label: molten_preserves_shell::FieldLabel<'_>,
    diagnostics: &mut impl DiagnosticSink,
) -> molten_node_host::error::Result<()> {
    validate_bounded_text(value, label, MAX_SERVICE_ID_BYTES, diagnostics)
}

pub(super) fn validate_bounded_value_count(count: BoundedCount<'_>) -> molten_node_host::error::Result<()> {
    if count.actual <= count.max_items {
        Ok(())
    } else {
        Err(molten_node_host::error::Failure::invalid_harness(format!(
            "{} count {} exceeds bound {}",
            count.label, count.actual, count.max_items
        )))
    }
}

pub(super) fn ensure_string_count(
    values: &[String],
    maximum: usize,
    label: &str,
) -> molten_node_host::error::Result<()> {
    validate_bounded_value_count(BoundedCount {
        actual: values.len(),
        max_items: maximum,
        label,
    })
}

pub(super) fn push_diagnostic(
    diagnostics: &mut impl DiagnosticSink,
    diagnostic: impl Into<String>,
) -> molten_node_host::error::Result<()> {
    diagnostics.push_bounded(diagnostic.into())
}

pub(super) fn is_alpn_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'/')
}

pub(super) fn refs_value(refs: &[String]) -> molten_node_host::error::Result<preserves::IOValue> {
    validate_bounded_value_count(BoundedCount {
        actual: refs.len(),
        max_items: MAX_REF_COUNT,
        label: "ref",
    })?;
    Ok(molten_preserves_shell::sequence(refs.iter().map(molten_preserves_shell::string).collect()))
}

pub(super) fn strings_value(values: &[String]) -> molten_node_host::error::Result<preserves::IOValue> {
    ensure_string_count(values, MAX_DIAGNOSTICS, "string")?;
    Ok(molten_preserves_shell::sequence(values.iter().map(molten_preserves_shell::string).collect()))
}

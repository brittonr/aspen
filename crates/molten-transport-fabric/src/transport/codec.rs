use super::*;

pub(super) struct RouterReceiptInput<'a> {
    pub(super) decision: &'a str,
    pub(super) operation: &'a str,
    pub(super) outcome: &'a str,
    pub(super) alpn: &'a str,
    pub(super) handler_kind: &'a str,
    pub(super) owner_namespace: &'a str,
    pub(super) handler_profile: &'a str,
    pub(super) registry_entry_ref: Option<&'a str>,
    pub(super) generation: Option<u64>,
    pub(super) previous_generation: Option<u64>,
    pub(super) authority_refs: &'a [String],
    pub(super) policy_refs: &'a [String],
    pub(super) resource_refs: &'a [String],
    pub(super) evidence_refs: &'a [String],
    pub(super) shutdown_evidence_ref: Option<&'a str>,
    pub(super) diagnostics: &'a [String],
}

pub(super) fn router_receipt_value(
    input: RouterReceiptInput<'_>,
) -> molten_node_host::error::Result<preserves::IOValue> {
    Ok(molten_preserves_shell::record("iroh-protocol-router-receipt-v1", vec![
        molten_preserves_shell::string(IROH_PROTOCOL_ROUTER_SCHEMA),
        molten_preserves_shell::record("decision", vec![molten_preserves_shell::string(input.decision)]),
        molten_preserves_shell::record("operation", vec![molten_preserves_shell::string(input.operation)]),
        molten_preserves_shell::record("outcome", vec![molten_preserves_shell::string(input.outcome)]),
        molten_preserves_shell::record("alpn", vec![molten_preserves_shell::string(input.alpn)]),
        molten_preserves_shell::record("handler", vec![molten_preserves_shell::string(input.handler_kind)]),
        molten_preserves_shell::record("owner", vec![molten_preserves_shell::string(input.owner_namespace)]),
        molten_preserves_shell::record("handler-profile", vec![molten_preserves_shell::string(input.handler_profile)]),
        molten_preserves_shell::record("registry-entry", vec![optional_string_value(input.registry_entry_ref)]),
        molten_preserves_shell::record("generation", vec![optional_u64_value(input.generation)]),
        molten_preserves_shell::record("previous-generation", vec![optional_u64_value(input.previous_generation)]),
        molten_preserves_shell::record("authority", vec![refs_value(input.authority_refs)?]),
        molten_preserves_shell::record("policy", vec![refs_value(input.policy_refs)?]),
        molten_preserves_shell::record("resource", vec![refs_value(input.resource_refs)?]),
        molten_preserves_shell::record("evidence", vec![refs_value(input.evidence_refs)?]),
        molten_preserves_shell::record("shutdown-evidence", vec![optional_string_value(input.shutdown_evidence_ref)]),
        molten_preserves_shell::record("diagnostics", vec![strings_value(input.diagnostics)?]),
        checks_value(&[
            ("authority-policy-resource-explicit", pass_fail(input.decision == "pass")),
            ("generationed-router", "pass"),
            ("alpn-registry-entry-bound", pass_fail(input.registry_entry_ref.is_some())),
            ("unsupported-alpn-denies-before-delivery", pass_fail(input.outcome != "unsupported-alpn")),
            ("transport-evidence-only", "pass"),
        ]),
    ]))
}

pub(super) struct FramedReceiptInput<'a> {
    pub(super) decision: &'a str,
    pub(super) alpn: &'a str,
    pub(super) peer: &'a str,
    pub(super) node: &'a str,
    pub(super) stream_id: &'a str,
    pub(super) sequence: u64,
    pub(super) declared_length: u64,
    pub(super) declared_envelope_ref: &'a str,
    pub(super) actual_envelope_ref: Option<&'a str>,
    pub(super) limit_profile_ref: &'a str,
    pub(super) authority_refs: &'a [String],
    pub(super) policy_refs: &'a [String],
    pub(super) resource_refs: &'a [String],
    pub(super) evidence_refs: &'a [String],
    pub(super) diagnostics: &'a [String],
}

pub(super) fn framed_receipt_value(
    input: FramedReceiptInput<'_>,
) -> molten_node_host::error::Result<preserves::IOValue> {
    Ok(molten_preserves_shell::record("iroh-framed-envelope-receipt-v1", vec![
        molten_preserves_shell::string(IROH_FRAMED_ENVELOPE_SCHEMA),
        molten_preserves_shell::record("decision", vec![molten_preserves_shell::string(input.decision)]),
        molten_preserves_shell::record("alpn", vec![molten_preserves_shell::string(input.alpn)]),
        molten_preserves_shell::record("peer", vec![molten_preserves_shell::string(input.peer)]),
        molten_preserves_shell::record("node", vec![molten_preserves_shell::string(input.node)]),
        molten_preserves_shell::record("stream", vec![molten_preserves_shell::string(input.stream_id)]),
        molten_preserves_shell::record("sequence", vec![molten_preserves_shell::u64_value(input.sequence)]),
        molten_preserves_shell::record("length", vec![molten_preserves_shell::u64_value(input.declared_length)]),
        molten_preserves_shell::record("declared-envelope", vec![molten_preserves_shell::string(
            input.declared_envelope_ref,
        )]),
        molten_preserves_shell::record("actual-envelope", vec![optional_string_value(input.actual_envelope_ref)]),
        molten_preserves_shell::record("limit-profile", vec![molten_preserves_shell::string(input.limit_profile_ref)]),
        molten_preserves_shell::record("authority", vec![refs_value(input.authority_refs)?]),
        molten_preserves_shell::record("policy", vec![refs_value(input.policy_refs)?]),
        molten_preserves_shell::record("resource", vec![refs_value(input.resource_refs)?]),
        molten_preserves_shell::record("evidence", vec![refs_value(input.evidence_refs)?]),
        molten_preserves_shell::record("diagnostics", vec![strings_value(input.diagnostics)?]),
        checks_value(&[
            ("canonical-preserves-frame", pass_fail(input.decision == "pass")),
            ("frame-limits-bound", pass_fail(input.decision == "pass")),
            ("declared-ref-matches-actual", pass_fail(input.decision == "pass")),
            ("transport-evidence-only", "pass"),
        ]),
    ]))
}

pub(super) fn service_session_receipt_value(
    input: &ServiceSessionInput,
    decision: &str,
    diagnostics: &[String],
) -> molten_node_host::error::Result<preserves::IOValue> {
    Ok(molten_preserves_shell::record("iroh-stream-session-receipt-v1", vec![
        molten_preserves_shell::string(IROH_STREAM_SESSION_SCHEMA),
        molten_preserves_shell::record("decision", vec![molten_preserves_shell::string(decision)]),
        molten_preserves_shell::record("service", vec![molten_preserves_shell::string(&input.service_id)]),
        molten_preserves_shell::record("operation", vec![molten_preserves_shell::string(&input.operation_id)]),
        molten_preserves_shell::record("interaction", vec![molten_preserves_shell::string(&input.interaction_kind)]),
        molten_preserves_shell::record("path", vec![molten_preserves_shell::string(&input.path_kind)]),
        molten_preserves_shell::record("request", vec![molten_preserves_shell::string(&input.request_ref)]),
        molten_preserves_shell::record("responses", vec![refs_value(&input.response_refs)?]),
        molten_preserves_shell::record("capability", vec![refs_value(&input.capability_refs)?]),
        molten_preserves_shell::record("policy", vec![refs_value(&input.policy_refs)?]),
        molten_preserves_shell::record("resource", vec![refs_value(&input.resource_refs)?]),
        molten_preserves_shell::record("alpn", vec![optional_string_value(input.alpn.as_deref())]),
        molten_preserves_shell::record("peer", vec![optional_string_value(input.peer.as_deref())]),
        molten_preserves_shell::record("node", vec![optional_string_value(input.node.as_deref())]),
        molten_preserves_shell::record("stream", vec![optional_string_value(input.stream_id.as_deref())]),
        molten_preserves_shell::record("frames", vec![refs_value(&input.frame_receipt_refs)?]),
        molten_preserves_shell::record("diagnostics", vec![strings_value(diagnostics)?]),
        checks_value(&[
            ("canonical-local-remote-model", pass_fail(decision == "pass")),
            (
                "remote-frames-bound",
                pass_fail(input.path_kind != "remote" || !input.frame_receipt_refs.is_empty()),
            ),
            ("postcard-not-canonical-boundary", "pass"),
        ]),
    ]))
}

pub(super) fn descriptor_from_input(
    input: &RouterOperationInput,
) -> molten_node_host::error::Result<ProtocolHandlerDescriptor> {
    Ok(ProtocolHandlerDescriptor {
        alpn: input.alpn.clone(),
        handler_kind: input.handler_kind.clone(),
        owner_namespace: input.owner_namespace.clone(),
        handler_profile: input.handler_profile.clone(),
        generation: input.generation,
        authority_refs: input.authority_refs.clone(),
        policy_refs: input.policy_refs.clone(),
        resource_refs: input.resource_refs.clone(),
        evidence_refs: input.evidence_refs.clone(),
        drain_policy: DEFAULT_ROUTER_DRAIN_POLICY.to_string(),
    })
}

pub(super) fn collect_alpn_diagnostic(
    alpn: &str,
    diagnostics: &mut impl DiagnosticSink,
) -> molten_node_host::error::Result<()> {
    validate_bounded_text(alpn, "ALPN", MAX_ALPN_BYTES, diagnostics)?;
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
    validate_bounded_text(handler, "handler kind", MAX_HANDLER_KIND_BYTES, diagnostics)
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

pub(super) fn validate_status(value: &str, allowed: &[&str], label: &str) -> molten_node_host::error::Result<()> {
    if allowed.iter().any(|allowed| allowed == &value) {
        Ok(())
    } else {
        Err(molten_node_host::error::Failure::invalid_harness(format!("unsupported {label} {value}")))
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
    validate_bounded_value_count(refs.len(), MAX_REF_COUNT, label)?;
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
    label: &str,
    maximum: usize,
    diagnostics: &mut impl DiagnosticSink,
) -> molten_node_host::error::Result<()> {
    if value.trim().is_empty() {
        return push_diagnostic(diagnostics, format!("{label} must not be empty"));
    }
    if value.len() > maximum {
        return push_diagnostic(diagnostics, format!("{label} length {} exceeds bound {maximum}", value.len()));
    }
    Ok(())
}

pub(super) fn validate_text(
    value: &str,
    label: &str,
    diagnostics: &mut impl DiagnosticSink,
) -> molten_node_host::error::Result<()> {
    validate_bounded_text(value, label, MAX_SERVICE_ID_BYTES, diagnostics)
}

pub(super) fn validate_bounded_value_count(
    actual: usize,
    maximum: usize,
    label: &str,
) -> molten_node_host::error::Result<()> {
    if actual <= maximum {
        Ok(())
    } else {
        Err(molten_node_host::error::Failure::invalid_harness(format!(
            "{label} count {actual} exceeds bound {maximum}"
        )))
    }
}

pub(super) fn ensure_string_count(
    values: &[String],
    maximum: usize,
    label: &str,
) -> molten_node_host::error::Result<()> {
    validate_bounded_value_count(values.len(), maximum, label)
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
    validate_bounded_value_count(refs.len(), MAX_REF_COUNT, "ref")?;
    Ok(molten_preserves_shell::sequence(refs.iter().map(molten_preserves_shell::string).collect()))
}

pub(super) fn strings_value(values: &[String]) -> molten_node_host::error::Result<preserves::IOValue> {
    ensure_string_count(values, MAX_DIAGNOSTICS, "string")?;
    Ok(molten_preserves_shell::sequence(values.iter().map(molten_preserves_shell::string).collect()))
}

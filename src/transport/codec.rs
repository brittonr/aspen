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

pub(super) fn router_receipt_value(input: RouterReceiptInput<'_>) -> crate::failures::Result<preserves::IOValue> {
    Ok(crate::codec::record("iroh-protocol-router-receipt-v1", vec![
        crate::codec::string(IROH_PROTOCOL_ROUTER_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("operation", vec![crate::codec::string(input.operation)]),
        crate::codec::record("outcome", vec![crate::codec::string(input.outcome)]),
        crate::codec::record("alpn", vec![crate::codec::string(input.alpn)]),
        crate::codec::record("handler", vec![crate::codec::string(input.handler_kind)]),
        crate::codec::record("owner", vec![crate::codec::string(input.owner_namespace)]),
        crate::codec::record("handler-profile", vec![crate::codec::string(input.handler_profile)]),
        crate::codec::record("registry-entry", vec![optional_string_value(input.registry_entry_ref)]),
        crate::codec::record("generation", vec![optional_u64_value(input.generation)]),
        crate::codec::record("previous-generation", vec![optional_u64_value(input.previous_generation)]),
        crate::codec::record("authority", vec![refs_value(input.authority_refs)?]),
        crate::codec::record("policy", vec![refs_value(input.policy_refs)?]),
        crate::codec::record("resource", vec![refs_value(input.resource_refs)?]),
        crate::codec::record("evidence", vec![refs_value(input.evidence_refs)?]),
        crate::codec::record("shutdown-evidence", vec![optional_string_value(input.shutdown_evidence_ref)]),
        crate::codec::record("diagnostics", vec![strings_value(input.diagnostics)?]),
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

pub(super) fn framed_receipt_value(input: FramedReceiptInput<'_>) -> crate::failures::Result<preserves::IOValue> {
    Ok(crate::codec::record("iroh-framed-envelope-receipt-v1", vec![
        crate::codec::string(IROH_FRAMED_ENVELOPE_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("alpn", vec![crate::codec::string(input.alpn)]),
        crate::codec::record("peer", vec![crate::codec::string(input.peer)]),
        crate::codec::record("node", vec![crate::codec::string(input.node)]),
        crate::codec::record("stream", vec![crate::codec::string(input.stream_id)]),
        crate::codec::record("sequence", vec![crate::codec::u64_value(input.sequence)]),
        crate::codec::record("length", vec![crate::codec::u64_value(input.declared_length)]),
        crate::codec::record("declared-envelope", vec![crate::codec::string(input.declared_envelope_ref)]),
        crate::codec::record("actual-envelope", vec![optional_string_value(input.actual_envelope_ref)]),
        crate::codec::record("limit-profile", vec![crate::codec::string(input.limit_profile_ref)]),
        crate::codec::record("authority", vec![refs_value(input.authority_refs)?]),
        crate::codec::record("policy", vec![refs_value(input.policy_refs)?]),
        crate::codec::record("resource", vec![refs_value(input.resource_refs)?]),
        crate::codec::record("evidence", vec![refs_value(input.evidence_refs)?]),
        crate::codec::record("diagnostics", vec![strings_value(input.diagnostics)?]),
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
) -> crate::failures::Result<preserves::IOValue> {
    Ok(crate::codec::record("iroh-stream-session-receipt-v1", vec![
        crate::codec::string(IROH_STREAM_SESSION_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(decision)]),
        crate::codec::record("service", vec![crate::codec::string(&input.service_id)]),
        crate::codec::record("operation", vec![crate::codec::string(&input.operation_id)]),
        crate::codec::record("interaction", vec![crate::codec::string(&input.interaction_kind)]),
        crate::codec::record("path", vec![crate::codec::string(&input.path_kind)]),
        crate::codec::record("request", vec![crate::codec::string(&input.request_ref)]),
        crate::codec::record("responses", vec![refs_value(&input.response_refs)?]),
        crate::codec::record("capability", vec![refs_value(&input.capability_refs)?]),
        crate::codec::record("policy", vec![refs_value(&input.policy_refs)?]),
        crate::codec::record("resource", vec![refs_value(&input.resource_refs)?]),
        crate::codec::record("alpn", vec![optional_string_value(input.alpn.as_deref())]),
        crate::codec::record("peer", vec![optional_string_value(input.peer.as_deref())]),
        crate::codec::record("node", vec![optional_string_value(input.node.as_deref())]),
        crate::codec::record("stream", vec![optional_string_value(input.stream_id.as_deref())]),
        crate::codec::record("frames", vec![refs_value(&input.frame_receipt_refs)?]),
        crate::codec::record("diagnostics", vec![strings_value(diagnostics)?]),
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
) -> crate::failures::Result<ProtocolHandlerDescriptor> {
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
) -> crate::failures::Result<()> {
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
) -> crate::failures::Result<()> {
    validate_bounded_text(handler, "handler kind", MAX_HANDLER_KIND_BYTES, diagnostics)
}

pub(super) fn validate_interaction_kind(
    kind: &str,
    diagnostics: &mut impl DiagnosticSink,
) -> crate::failures::Result<()> {
    if matches!(kind, "unary" | "server-streaming" | "client-streaming" | "bidirectional-streaming") {
        Ok(())
    } else {
        push_diagnostic(diagnostics, format!("unsupported service interaction kind {kind}"))
    }
}

pub(super) fn validate_path_kind(kind: &str, diagnostics: &mut impl DiagnosticSink) -> crate::failures::Result<()> {
    if matches!(kind, "local" | "remote") {
        Ok(())
    } else {
        push_diagnostic(diagnostics, format!("unsupported service session path {kind}"))
    }
}

pub(super) fn validate_status(value: &str, allowed: &[&str], label: &str) -> crate::failures::Result<()> {
    if allowed.iter().any(|allowed| allowed == &value) {
        Ok(())
    } else {
        Err(crate::failures::Failure::invalid_harness(format!("unsupported {label} {value}")))
    }
}

pub(super) fn validate_port(
    value: Option<u64>,
    label: &str,
    diagnostics: &mut impl DiagnosticSink,
) -> crate::failures::Result<()> {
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
) -> crate::failures::Result<()> {
    match value {
        Some(reference) => collect_ref_diagnostics(&[reference.to_string()], label, diagnostics),
        None => push_diagnostic(diagnostics, format!("{label} ref is required")),
    }
}

pub(super) fn collect_ref_diagnostics(
    refs: &[String],
    label: &str,
    diagnostics: &mut impl DiagnosticSink,
) -> crate::failures::Result<()> {
    validate_bounded_value_count(refs.len(), MAX_REF_COUNT, label)?;
    for reference in refs {
        if let Err(error) = crate::codec::validate_content_ref(reference) {
            push_diagnostic(diagnostics, format!("invalid {label} ref {reference}: {error}"))?;
        }
    }
    Ok(())
}

pub(super) fn validate_optional_ref(value: Option<&str>, label: &str) -> crate::failures::Result<()> {
    if let Some(reference) = value {
        crate::codec::validate_content_ref(reference).map_err(|error| {
            crate::failures::Failure::invalid_harness(format!("invalid {label} ref {reference}: {error}"))
        })?;
    }
    Ok(())
}

pub(super) fn validate_bounded_text(
    value: &str,
    label: &str,
    maximum: usize,
    diagnostics: &mut impl DiagnosticSink,
) -> crate::failures::Result<()> {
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
) -> crate::failures::Result<()> {
    validate_bounded_text(value, label, MAX_SERVICE_ID_BYTES, diagnostics)
}

pub(super) fn validate_bounded_value_count(actual: usize, maximum: usize, label: &str) -> crate::failures::Result<()> {
    if actual <= maximum {
        Ok(())
    } else {
        Err(crate::failures::Failure::invalid_harness(format!("{label} count {actual} exceeds bound {maximum}")))
    }
}

pub(super) fn ensure_string_count(values: &[String], maximum: usize, label: &str) -> crate::failures::Result<()> {
    validate_bounded_value_count(values.len(), maximum, label)
}

pub(super) fn push_diagnostic(
    diagnostics: &mut impl DiagnosticSink,
    diagnostic: impl Into<String>,
) -> crate::failures::Result<()> {
    diagnostics.push_bounded(diagnostic.into())
}

pub(super) fn is_alpn_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'/')
}

pub(super) fn refs_value(refs: &[String]) -> crate::failures::Result<preserves::IOValue> {
    validate_bounded_value_count(refs.len(), MAX_REF_COUNT, "ref")?;
    Ok(crate::codec::sequence(refs.iter().map(crate::codec::string).collect()))
}

pub(super) fn strings_value(values: &[String]) -> crate::failures::Result<preserves::IOValue> {
    ensure_string_count(values, MAX_DIAGNOSTICS, "string")?;
    Ok(crate::codec::sequence(values.iter().map(crate::codec::string).collect()))
}

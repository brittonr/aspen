use super::*;

pub fn connectivity_probe_receipt(
    input: &ConnectivityProbeInput,
) -> molten_node_host::error::Result<DiagnosticDecision> {
    let mut diagnostics = Vec::new();
    validate_text(&input.source_node, molten_preserves_shell::FieldLabel("source node"), &mut diagnostics)?;
    validate_text(&input.target_node, molten_preserves_shell::FieldLabel("target node"), &mut diagnostics)?;
    collect_ref_diagnostics(std::slice::from_ref(&input.expected_endpoint_ref), "expected endpoint", &mut diagnostics)?;
    if let Some(observed) = &input.observed_endpoint_ref {
        collect_ref_diagnostics(std::slice::from_ref(observed), "observed endpoint", &mut diagnostics)?;
        if observed != &input.expected_endpoint_ref {
            push_diagnostic(&mut diagnostics, "observed endpoint identity does not match expected endpoint")?;
        }
    } else {
        push_diagnostic(&mut diagnostics, "no observed endpoint identity")?;
    }
    collect_ref_diagnostics(&input.authority_refs, "authority", &mut diagnostics)?;
    collect_ref_diagnostics(&input.policy_refs, "policy", &mut diagnostics)?;
    collect_ref_diagnostics(&input.resource_refs, "resource", &mut diagnostics)?;
    collect_ref_diagnostics(&input.evidence_refs, "evidence", &mut diagnostics)?;
    let path_status = if input.direct_path_status == "pass" {
        "direct"
    } else if input.relay_path_status == "pass" {
        push_diagnostic(&mut diagnostics, "relay-only diagnostic path; direct path did not pass")?;
        "relay-only"
    } else if input.timeout_ms.is_some() {
        push_diagnostic(&mut diagnostics, "connectivity probe timed out")?;
        "timeout"
    } else {
        push_diagnostic(&mut diagnostics, "connectivity probe did not find a passing path")?;
        "deny"
    };
    let decision = if diagnostics.iter().any(|diagnostic| {
        diagnostic.contains("identity") || diagnostic.contains("timed out") || diagnostic.contains("did not find")
    }) {
        "deny"
    } else if path_status == "relay-only" {
        "degraded"
    } else {
        "pass"
    }
    .to_string();
    let receipt_value = molten_preserves_shell::record("network-connectivity-probe-receipt-v1", vec![
        molten_preserves_shell::string(NETWORK_CONNECTIVITY_PROBE_SCHEMA),
        molten_preserves_shell::record("decision", vec![molten_preserves_shell::string(&decision)]),
        molten_preserves_shell::record("source", vec![molten_preserves_shell::string(&input.source_node)]),
        molten_preserves_shell::record("target", vec![molten_preserves_shell::string(&input.target_node)]),
        molten_preserves_shell::record("path", vec![molten_preserves_shell::string(path_status)]),
        molten_preserves_shell::record("expected-endpoint", vec![molten_preserves_shell::string(
            &input.expected_endpoint_ref,
        )]),
        molten_preserves_shell::record("observed-endpoint", vec![optional_string_value(
            input.observed_endpoint_ref.as_deref(),
        )]),
        molten_preserves_shell::record("authority", vec![refs_value(&input.authority_refs)?]),
        molten_preserves_shell::record("policy", vec![refs_value(&input.policy_refs)?]),
        molten_preserves_shell::record("resource", vec![refs_value(&input.resource_refs)?]),
        molten_preserves_shell::record("evidence", vec![refs_value(&input.evidence_refs)?]),
        molten_preserves_shell::record("diagnostics", vec![strings_value(&diagnostics)?]),
        checks_value(&[
            ("connectivity-diagnostic-only", "pass"),
            ("no-state-mutation", pass_fail(decision != "pass" || !input.evidence_refs.is_empty())),
            ("transport-does-not-grant-authority", "pass"),
        ]),
    ]);
    Ok(DiagnosticDecision {
        decision,
        diagnostics,
        receipt_value,
    })
}

pub fn port_mapping_receipt(input: &PortMappingInput) -> molten_node_host::error::Result<DiagnosticDecision> {
    let mut diagnostics = Vec::new();
    validate_status(&input.mode, &["probe", "mutate"], molten_preserves_shell::FieldLabel("port mapping mode"))?;
    validate_bounded_value_count(BoundedCount {
        actual: input.available_protocols.len(),
        max_items: MAX_NETWORK_OBSERVATIONS,
        label: "available protocol",
    })?;
    let is_protocol_available = input.available_protocols.iter().any(|protocol| protocol == &input.protocol);
    if !is_protocol_available {
        push_diagnostic(&mut diagnostics, "requested port mapping protocol unavailable")?;
    }
    if input.mode == "mutate" {
        collect_required_optional_ref(input.requester_ref.as_deref(), "requester", &mut diagnostics)?;
        collect_required_optional_ref(input.identity_ref.as_deref(), "node identity", &mut diagnostics)?;
        collect_ref_diagnostics(&input.authority_refs, "authority", &mut diagnostics)?;
        collect_ref_diagnostics(&input.policy_refs, "policy", &mut diagnostics)?;
        collect_ref_diagnostics(&input.resource_refs, "resource", &mut diagnostics)?;
        collect_ref_diagnostics(&input.operator_evidence_refs, "operator evidence", &mut diagnostics)?;
        validate_port(input.external_port, "external port", &mut diagnostics)?;
        validate_port(input.internal_port, "internal port", &mut diagnostics)?;
        match input.duration_seconds {
            Some(duration) if duration <= MAX_PORT_DURATION_SECONDS => {}
            Some(_) => push_diagnostic(&mut diagnostics, "port mapping duration exceeds bound")?,
            None => push_diagnostic(&mut diagnostics, "port mapping mutation requires duration")?,
        }
    }
    let decision = if diagnostics.is_empty() {
        "pass"
    } else if input.mode == "probe" {
        "degraded"
    } else {
        "deny"
    }
    .to_string();
    let receipt_value = molten_preserves_shell::record("network-port-mapping-receipt-v1", vec![
        molten_preserves_shell::string(NETWORK_PORT_MAPPING_SCHEMA),
        molten_preserves_shell::record("decision", vec![molten_preserves_shell::string(&decision)]),
        molten_preserves_shell::record("mode", vec![molten_preserves_shell::string(&input.mode)]),
        molten_preserves_shell::record("protocol", vec![molten_preserves_shell::string(&input.protocol)]),
        molten_preserves_shell::record("requester", vec![optional_string_value(input.requester_ref.as_deref())]),
        molten_preserves_shell::record("node", vec![optional_string_value(input.identity_ref.as_deref())]),
        molten_preserves_shell::record("external-port", vec![optional_u64_value(input.external_port)]),
        molten_preserves_shell::record("internal-port", vec![optional_u64_value(input.internal_port)]),
        molten_preserves_shell::record("duration-seconds", vec![optional_u64_value(input.duration_seconds)]),
        molten_preserves_shell::record("available-protocols", vec![molten_preserves_shell::sequence(
            input.available_protocols.iter().map(molten_preserves_shell::string).collect(),
        )]),
        molten_preserves_shell::record("authority", vec![refs_value(&input.authority_refs)?]),
        molten_preserves_shell::record("policy", vec![refs_value(&input.policy_refs)?]),
        molten_preserves_shell::record("resource", vec![refs_value(&input.resource_refs)?]),
        molten_preserves_shell::record("operator-evidence", vec![refs_value(&input.operator_evidence_refs)?]),
        molten_preserves_shell::record("diagnostics", vec![strings_value(&diagnostics)?]),
        checks_value(&[
            ("probe-does-not-mutate", pass_fail(input.mode == "probe")),
            ("mutation-deny-by-default", pass_fail(input.mode != "mutate" || decision == "pass")),
            ("authority-policy-resource-explicit", pass_fail(input.mode != "mutate" || diagnostics.is_empty())),
        ]),
    ]);
    Ok(DiagnosticDecision {
        decision,
        diagnostics,
        receipt_value,
    })
}

pub fn watcher_snapshot_value(input: &NetworkWatcherInput) -> molten_node_host::error::Result<DiagnosticDecision> {
    let mut diagnostics = Vec::new();
    validate_text(&input.node, molten_preserves_shell::FieldLabel("watcher node"), &mut diagnostics)?;
    validate_text(&input.interface_state, molten_preserves_shell::FieldLabel("interface state"), &mut diagnostics)?;
    validate_text(&input.address_state, molten_preserves_shell::FieldLabel("address state"), &mut diagnostics)?;
    validate_text(&input.default_route, molten_preserves_shell::FieldLabel("default route"), &mut diagnostics)?;
    validate_text(&input.relay_state, molten_preserves_shell::FieldLabel("relay state"), &mut diagnostics)?;
    validate_text(&input.endpoint_state, molten_preserves_shell::FieldLabel("endpoint state"), &mut diagnostics)?;
    if input.retained_event_count > input.observed_event_count {
        push_diagnostic(&mut diagnostics, "retained watcher event count exceeds observed event count")?;
    }
    let retained_event_count = usize::try_from(input.retained_event_count).map_err(|error| {
        molten_node_host::error::Failure::invalid_harness(format!("retained watcher event count unsupported: {error}"))
    })?;
    if retained_event_count > MAX_WATCHER_ITEMS {
        push_diagnostic(&mut diagnostics, "retained watcher events exceed latest-state bound")?;
    }
    collect_ref_diagnostics(&input.evidence_refs, "watcher evidence", &mut diagnostics)?;
    let decision = if diagnostics.is_empty() { "pass" } else { "degraded" }.to_string();
    let receipt_value = molten_preserves_shell::record("network-watcher-snapshot-v1", vec![
        molten_preserves_shell::string(NETWORK_WATCHER_SNAPSHOT_SCHEMA),
        molten_preserves_shell::record("decision", vec![molten_preserves_shell::string(&decision)]),
        molten_preserves_shell::record("node", vec![molten_preserves_shell::string(&input.node)]),
        molten_preserves_shell::record("interface", vec![molten_preserves_shell::string(&input.interface_state)]),
        molten_preserves_shell::record("address", vec![molten_preserves_shell::string(&input.address_state)]),
        molten_preserves_shell::record("default-route", vec![molten_preserves_shell::string(&input.default_route)]),
        molten_preserves_shell::record("relay", vec![molten_preserves_shell::string(&input.relay_state)]),
        molten_preserves_shell::record("endpoint", vec![molten_preserves_shell::string(&input.endpoint_state)]),
        molten_preserves_shell::record("observed-events", vec![molten_preserves_shell::u64_value(
            input.observed_event_count,
        )]),
        molten_preserves_shell::record("retained-events", vec![molten_preserves_shell::u64_value(
            input.retained_event_count,
        )]),
        molten_preserves_shell::record("evidence", vec![refs_value(&input.evidence_refs)?]),
        molten_preserves_shell::record("diagnostics", vec![strings_value(&diagnostics)?]),
        checks_value(&[
            ("latest-state-only", "pass"),
            ("bounded-event-buffer", pass_fail(retained_event_count <= MAX_WATCHER_ITEMS)),
            ("watcher-diagnostic-only", "pass"),
        ]),
    ]);
    Ok(DiagnosticDecision {
        decision,
        diagnostics,
        receipt_value,
    })
}

pub fn metrics_snapshot(input: &MetricsSnapshotInput) -> molten_node_host::error::Result<MetricsSnapshotDecision> {
    let mut diagnostics = Vec::new();
    validate_text(&input.node, molten_preserves_shell::FieldLabel("metrics node"), &mut diagnostics)?;
    collect_ref_diagnostics(std::slice::from_ref(&input.scrape_ref), "scrape", &mut diagnostics)?;
    collect_ref_diagnostics(&input.policy_refs, "policy", &mut diagnostics)?;
    collect_ref_diagnostics(&input.redaction_refs, "redaction", &mut diagnostics)?;
    validate_bounded_value_count(BoundedCount {
        actual: input.samples.len(),
        max_items: MAX_METRIC_SAMPLES,
        label: "metric sample",
    })?;
    let openmetrics = render_openmetrics(input, &mut diagnostics)?;
    if openmetrics.len() > MAX_OPENMETRICS_BYTES {
        push_diagnostic(&mut diagnostics, "OpenMetrics snapshot exceeds byte bound")?;
    }
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" }.to_string();
    let metric_refs = input
        .samples
        .iter()
        .map(|sample| {
            molten_preserves_shell::record("metric", vec![
                molten_preserves_shell::string(&sample.name),
                molten_preserves_shell::string(&sample.kind),
                molten_preserves_shell::u64_value(sample.value),
            ])
        })
        .collect();
    let receipt_value = molten_preserves_shell::record("metrics-snapshot-receipt-v1", vec![
        molten_preserves_shell::string(METRICS_SNAPSHOT_SCHEMA),
        molten_preserves_shell::record("decision", vec![molten_preserves_shell::string(&decision)]),
        molten_preserves_shell::record("node", vec![molten_preserves_shell::string(&input.node)]),
        molten_preserves_shell::record("scrape", vec![molten_preserves_shell::string(&input.scrape_ref)]),
        molten_preserves_shell::record("policy", vec![refs_value(&input.policy_refs)?]),
        molten_preserves_shell::record("redaction", vec![refs_value(&input.redaction_refs)?]),
        molten_preserves_shell::record("metrics", vec![molten_preserves_shell::sequence(metric_refs)]),
        molten_preserves_shell::record("openmetrics-ref", vec![molten_preserves_shell::string(
            molten_preserves_shell::content_ref_from_bytes(openmetrics.as_bytes()),
        )]),
        molten_preserves_shell::record("diagnostics", vec![strings_value(&diagnostics)?]),
        checks_value(&[
            ("labels-bounded", pass_fail(diagnostics.is_empty())),
            ("labels-redacted", pass_fail(diagnostics.is_empty())),
            ("metrics-do-not-grant-admission", "pass"),
        ]),
    ]);
    Ok(MetricsSnapshotDecision {
        decision,
        diagnostics,
        openmetrics,
        receipt_value,
    })
}

pub fn external_diagnostics_bridge_receipt(
    input: &ExternalDiagnosticsBridgeInput,
) -> molten_node_host::error::Result<DiagnosticDecision> {
    let mut diagnostics = Vec::new();
    validate_status(
        &input.mode,
        &["push", "remote-request"],
        molten_preserves_shell::FieldLabel("external diagnostics mode"),
    )?;
    if !input.enabled {
        push_diagnostic(&mut diagnostics, "external diagnostics bridge disabled by default")?;
    } else {
        collect_required_optional_ref(input.target_service_ref.as_deref(), "target service", &mut diagnostics)?;
        collect_required_optional_ref(
            input.api_secret_provenance_ref.as_deref(),
            "api secret provenance",
            &mut diagnostics,
        )?;
        collect_required_optional_ref(input.expiry_ref.as_deref(), "bridge expiry", &mut diagnostics)?;
        collect_ref_diagnostics(&input.capability_refs, "capability", &mut diagnostics)?;
        collect_ref_diagnostics(&input.policy_refs, "policy", &mut diagnostics)?;
        collect_ref_diagnostics(&input.redaction_policy_refs, "redaction policy", &mut diagnostics)?;
        collect_ref_diagnostics(&input.operator_evidence_refs, "operator evidence", &mut diagnostics)?;
    }
    let decision = if input.enabled && diagnostics.is_empty() {
        "pass"
    } else {
        "deny"
    }
    .to_string();
    let enabled_text = if input.enabled { "true" } else { "false" };
    let rec = |label: &'static str, value| molten_preserves_shell::record(label, vec![value]);
    let receipt_value = molten_preserves_shell::record("external-diagnostics-bridge-receipt-v1", vec![
        molten_preserves_shell::string(EXTERNAL_DIAGNOSTICS_BRIDGE_SCHEMA),
        rec("decision", molten_preserves_shell::string(&decision)),
        rec("mode", molten_preserves_shell::string(&input.mode)),
        rec("enabled", molten_preserves_shell::string(enabled_text)),
        rec("target-service", optional_string_value(input.target_service_ref.as_deref())),
        rec("capability", refs_value(&input.capability_refs)?),
        rec("policy", refs_value(&input.policy_refs)?),
        rec("redaction-policy", refs_value(&input.redaction_policy_refs)?),
        rec("api-secret-provenance", optional_string_value(input.api_secret_provenance_ref.as_deref())),
        rec("operator-evidence", refs_value(&input.operator_evidence_refs)?),
        rec("expiry", optional_string_value(input.expiry_ref.as_deref())),
        rec("diagnostics", strings_value(&diagnostics)?),
        checks_value(&[
            ("disabled-by-default", pass_fail(!input.enabled || decision == "pass")),
            ("secret-redacted", "pass"),
            ("remote-requests-still-router-admitted", "pass"),
        ]),
    ]);
    Ok(DiagnosticDecision {
        decision,
        diagnostics,
        receipt_value,
    })
}

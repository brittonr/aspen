use super::super::*;

const _: () = assert!(MAX_NODE_DIAGNOSTICS > 0);

pub(in super::super) struct GateScan {
    pub(in super::super) validation_refs: Vec<String>,
    pub(in super::super) diagnostics: Vec<String>,
}

pub(in super::super) struct AdapterStart {
    pub(in super::super) values: Vec<IoValue>,
    pub(in super::super) receipts: Vec<NodeAdapterReceiptRef>,
}

pub(in super::super) fn validate_start_input(config: &NodeConfig, input: &NodeRuntimeStartInput) -> Result<()> {
    validate_refs(&input.index_receipt_refs, "node runtime index receipt ref")?;
    validate_refs(&input.source_gate_receipt_refs, "node runtime source gate receipt ref")?;
    validate_refs(&input.profile_metadata_refs, "node runtime profile metadata ref")?;
    validate_refs(&input.capability_receipt_refs, "node runtime capability receipt ref")?;
    validate_refs(&input.resource_receipt_refs, "node runtime resource receipt ref")?;
    validate_refs(&input.version_refs, "node runtime version ref")?;
    ensure_count_at_most(
        crate::bounded::CountBound {
            count: config.adapters.len(),
            maximum: MAX_NODE_ADAPTERS,
        },
        "node runtime adapters",
    )?;
    ensure_count_at_most(
        crate::bounded::CountBound {
            count: input.source_gate_receipt_refs.len(),
            maximum: MAX_NODE_SOURCE_GATE_RECEIPTS,
        },
        "node runtime source gate receipt refs",
    )?;
    ensure_count_at_most(
        crate::bounded::CountBound {
            count: input.source_gate_receipt_values.len(),
            maximum: MAX_NODE_SOURCE_GATE_RECEIPTS,
        },
        "node runtime source gate receipt values",
    )?;
    debug_assert!(config.adapters.len() <= MAX_NODE_ADAPTERS);
    debug_assert!(input.source_gate_receipt_refs.len() <= MAX_NODE_SOURCE_GATE_RECEIPTS);
    validate_ref(&input.identity_receipt_ref, crate::codec::FieldLabel("node runtime identity receipt ref"))
}

pub(in super::super) fn startup_diagnostics(config: &NodeConfig, input: &NodeRuntimeStartInput) -> Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    let mut push =
        |msg: String| push_bounded(&mut diagnostics, msg, MAX_NODE_DIAGNOSTICS, "node runtime startup diagnostics");
    let missing = missing_required_adapters(&config.adapters);
    if !missing.is_empty() {
        push(format!("missing required node runtime adapters: {}", missing.join(",")))?;
    }
    if input.index_receipt_refs.is_empty() {
        push("node runtime startup requires adapter index verification receipts".to_string())?;
    }
    if input.source_gate_receipt_refs.is_empty() {
        push("node runtime startup requires strict Octet source gate receipt refs".to_string())?;
    }
    if input.resource_receipt_refs.is_empty() {
        push("node runtime startup requires resource profile receipts".to_string())?;
    }
    if input.profile_metadata_refs.is_empty() {
        push("node runtime startup requires production profile metadata refs".to_string())?;
    }
    if input.source_gate_receipt_refs.len() != input.source_gate_receipt_values.len() {
        push("node runtime source gate refs must have matching receipt values".to_string())?;
    }
    debug_assert!(diagnostics.len() <= MAX_NODE_DIAGNOSTICS);
    debug_assert!(missing.is_empty() || !diagnostics.is_empty());
    Ok(diagnostics)
}

pub(in super::super) fn scan_gates(config_ref: &str, input: &NodeRuntimeStartInput) -> Result<GateScan> {
    let mut validation_refs = Vec::with_capacity(input.source_gate_receipt_values.len());
    let mut diagnostics = Vec::new();
    let consumer = "node-startup".to_string();
    let subject_ref = config_ref.to_string();
    for (index, value) in input.source_gate_receipt_values.iter().enumerate() {
        let validation = crate::quality::verify_tree_lint_check(&crate::quality::SourceCheckValidationInput {
            consumer: consumer.clone(),
            subject_ref: subject_ref.clone(),
            receipt_value: Some(value.clone()),
            source_scope: Vec::new(),
        })?;
        if let Some(expected_ref) = input.source_gate_receipt_refs.get(index)
            && validation.gate_receipt_ref.as_ref() != Some(expected_ref)
        {
            push_bounded(
                &mut diagnostics,
                format!(
                    "node runtime source gate ref {expected_ref} does not match validated receipt {:?}",
                    validation.gate_receipt_ref
                ),
                MAX_NODE_DIAGNOSTICS,
                "node runtime startup diagnostics",
            )?;
        }
        push_bounded(
            &mut validation_refs,
            validation.validation_ref.clone(),
            MAX_NODE_SOURCE_GATE_RECEIPTS,
            "node runtime source gate validation refs",
        )?;
        if validation.decision != "pass" {
            push_bounded(
                &mut diagnostics,
                format!("node runtime strict Octet source gate validation {} denied", validation.validation_ref),
                MAX_NODE_DIAGNOSTICS,
                "node runtime startup diagnostics",
            )?;
        }
    }
    debug_assert_eq!(validation_refs.len(), input.source_gate_receipt_values.len());
    debug_assert!(diagnostics.len() <= MAX_NODE_DIAGNOSTICS);
    Ok(GateScan {
        validation_refs,
        diagnostics,
    })
}

pub(in super::super) fn adapter_start(
    ordered: &[NodeAdapterBinding],
    input: &NodeRuntimeStartInput,
    decision: &str,
    diagnostics: &[String],
) -> Result<AdapterStart> {
    let mut values = Vec::with_capacity(ordered.len());
    for adapter in ordered {
        values.push(node_adapter_lifecycle_receipt_value(&AdapterLifecycleReceiptInput {
            operation: "start",
            decision,
            adapter,
            index_receipt_refs: &input.index_receipt_refs,
            resource_receipt_refs: &input.resource_receipt_refs,
            diagnostics,
        })?);
    }
    let mut receipts = Vec::with_capacity(ordered.len());
    for (adapter, receipt) in ordered.iter().zip(values.iter()) {
        receipts.push(NodeAdapterReceiptRef {
            name: adapter.name.clone(),
            receipt_ref: canonical_hash(receipt)?,
        });
    }
    debug_assert_eq!(values.len(), ordered.len());
    debug_assert_eq!(receipts.len(), ordered.len());
    Ok(AdapterStart { values, receipts })
}

/// Explicit receipt-only composition for pure/domain tests; not normal daemon admission.
pub fn start_node_runtime(input: &NodeRuntimeStartInput) -> Result<NodeRuntimeStart> {
    start_node_runtime_with_gate(input, StartGate::Scan)
}

pub fn start_node_runtime_with_source_gate(
    input: &NodeRuntimeStartInput,
    gate: &ValidatedNodeSourceGate,
) -> Result<NodeRuntimeStart> {
    start_node_runtime_with_gate(input, StartGate::Authenticated(gate))
}

/// Local dogfood composition over an unqualified fixture gate. The startup receipt binds the
/// fixture validation ref, records the strict Octet source-gate check as failed and carries the
/// fixture marker.
// r[impl molten.operator_dogfood_node_workflow.spec.unqualified_fixture_gate]
pub(crate) fn start_node_runtime_with_unqualified_fixture_gate(
    input: &NodeRuntimeStartInput,
    fixture: &crate::quality::UnqualifiedFixtureGate,
) -> Result<NodeRuntimeStart> {
    start_node_runtime_with_gate(input, StartGate::UnqualifiedFixture(fixture))
}

#[derive(Clone, Copy)]
#[octet::sealed_enum]
pub(in super::super) enum StartGate<'a> {
    Scan,
    Authenticated(&'a ValidatedNodeSourceGate),
    UnqualifiedFixture(&'a crate::quality::UnqualifiedFixtureGate),
}

pub(in super::super) fn start_node_runtime_with_gate(
    input: &NodeRuntimeStartInput,
    gate: StartGate<'_>,
) -> Result<NodeRuntimeStart> {
    let config = parse_node_config(&input.config_value)?;
    validate_start_input(&config, input)?;
    let ordered = deterministic_adapter_bindings(&config.adapters);
    let mut diagnostics = startup_diagnostics(&config, input)?;
    let gate_scan = match gate {
        StartGate::Scan => scan_gates(&config.config_ref, input)?,
        StartGate::Authenticated(gate) => admitted_gate_scan(input, gate)?,
        StartGate::UnqualifiedFixture(fixture) => fixture_gate_scan(input, fixture)?,
    };
    for diagnostic in gate_scan.diagnostics {
        push_bounded(&mut diagnostics, diagnostic, MAX_NODE_DIAGNOSTICS, "node runtime startup diagnostics")?;
    }
    let source_gate_validation_refs = gate_scan.validation_refs;
    let has_valid_source_gate_values = !source_gate_validation_refs.is_empty()
        && diagnostics
            .iter()
            .all(|diagnostic| !diagnostic.contains("source gate") && !diagnostic.contains("Source gate"));
    if !has_valid_source_gate_values
        && !input.source_gate_receipt_refs.is_empty()
        && input.source_gate_receipt_values.is_empty()
    {
        push_bounded(
            &mut diagnostics,
            "node runtime source gate refs lack validated receipt content".to_string(),
            MAX_NODE_DIAGNOSTICS,
            "node runtime startup diagnostics",
        )?;
    }
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let adapter_start = adapter_start(&ordered, input, decision, &diagnostics)?;
    let startup_value = node_startup_receipt_value(&StartupReceiptValueInput {
        decision,
        config: &config,
        identity_receipt_ref: &input.identity_receipt_ref,
        adapter_receipts: &adapter_start.receipts,
        source_gate_receipt_refs: &input.source_gate_receipt_refs,
        source_gate_validation_refs: &source_gate_validation_refs,
        profile_metadata_refs: &input.profile_metadata_refs,
        capability_receipt_refs: &input.capability_receipt_refs,
        resource_receipt_refs: &input.resource_receipt_refs,
        version_refs: &input.version_refs,
        diagnostics: &diagnostics,
        is_unqualified_fixture_gate: matches!(gate, StartGate::UnqualifiedFixture(_)),
    })?;
    let startup_receipt = parse_node_startup_receipt(&startup_value)?;
    debug_assert!(matches!(decision, "pass" | "deny"));
    debug_assert_eq!(startup_receipt.decision, decision);
    Ok(NodeRuntimeStart {
        decision: decision.to_string(),
        config,
        adapter_receipt_values: adapter_start.values,
        adapter_receipts: adapter_start.receipts,
        startup_receipt,
    })
}

pub fn parse_node_config(value: &IoValue) -> Result<NodeConfig> {
    let fields = value
        .collect_simple_record("node-config-v1", Some(9))
        .ok_or_else(|| Failure::invalid_harness("expected <node-config-v1 ...>"))?;
    crate::codec::require_schema_field(&fields[0], NODE_CONFIG_SCHEMA, crate::codec::FieldLabel("node config"))?;
    let checks = parse_checks(&fields[8])?;
    require_check(&checks, "explicit-state-root", crate::codec::FieldLabel("node config"))?;
    require_check(&checks, "no-ambient-authority", crate::codec::FieldLabel("node config"))?;
    let adapters = parse_adapter_bindings(&fields[3])?;
    if adapters.is_empty() {
        return Err(Failure::invalid_harness("node config requires explicit adapter profiles"));
    }
    debug_assert_eq!(fields.fields_iter().count(), 9);
    debug_assert!(!adapters.is_empty());
    Ok(NodeConfig {
        config_ref: canonical_hash(value)?,
        identity_ref: record_ref(&fields[1], "node-id")?,
        state_root_ref: record_ref(&fields[2], "state-root")?,
        adapters,
        policy_refs: record_ref_sequence(&fields[4], "policy")?,
        capability_refs: record_ref_sequence(&fields[5], "capability")?,
        resource_refs: record_ref_sequence(&fields[6], "resource")?,
        effect_profile_refs: record_ref_sequence(&fields[7], "effects")?,
        checks,
        value: value.clone(),
    })
}

pub struct AdapterReceiptInput<'a> {
    pub operation: &'a str,
    pub decision: &'a str,
    pub adapter: &'a NodeAdapterBinding,
    pub diagnostics: &'a [String],
}

pub fn node_adapter_receipt_value(input: AdapterReceiptInput<'_>) -> Result<IoValue> {
    node_adapter_lifecycle_receipt_value(&AdapterLifecycleReceiptInput {
        operation: input.operation,
        decision: input.decision,
        adapter: input.adapter,
        index_receipt_refs: &[],
        resource_receipt_refs: &[],
        diagnostics: input.diagnostics,
    })
}

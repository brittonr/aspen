use super::*;

/// Inputs to a VM shard run. Every field is an observed artifact, never a claimed outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NixosVmShardRunInput<'a> {
    pub shard_id: &'a str,
    pub topology_value: &'a IoValue,
    pub node_evidence_values: &'a [IoValue],
    /// Canonical identity, startup, health, control-loop and heartbeat receipts that the node
    /// evidence names.
    pub node_receipt_values: &'a [IoValue],
    /// The sender's live send receipt and the receiver's live receive transport receipt.
    pub transport_values: &'a [IoValue],
    pub test_run_value: &'a IoValue,
    /// Canonical child receipts; every child workflow ref of the test run must be supplied.
    pub child_artifact_values: &'a [IoValue],
    pub expected_nodes: &'a [String],
    pub diagnostic_log_refs: &'a [String],
    pub unavailable: bool,
    pub caveats: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NixosVmShardRunReceipt {
    pub decision: String,
    /// Derived: `executable-vm` only when every node observation verified, else `diagnostic-only`.
    pub evidence_scope: String,
    pub diagnostics: Vec<String>,
    pub shard_ref: String,
    /// BLAKE3 over the canonical derivation record of every other shard field.
    pub derivation_ref: String,
    pub value: IoValue,
}

pub(super) struct ShardFacts<'a> {
    pub(super) validation: &'a NixosVmEvidence,
    pub(super) package_ref: &'a str,
    pub(super) observations: &'a [NodeObservation],
    pub(super) transport_refs: &'a [String],
    pub(super) child_refs: &'a [String],
    pub(super) diagnostics: &'a [String],
    pub(super) decision: &'a str,
    pub(super) evidence_scope: &'a str,
}

/// Field labels of the derived `shard-run.v2` layout, after the schema string.
pub(super) const SHARD_RUN_FIELD_LABELS: [&str; SHARD_RUN_ARITY - 1] = [
    "decision",
    "validation",
    "shard",
    "test-run",
    "topology",
    "package",
    "evidence-scope",
    "node-evidence",
    "node-observations",
    "transport",
    "children",
    "diagnostic-logs",
    "unavailable",
    "diagnostics",
    "caveats",
    "checks",
    "derivation",
];

// r[impl molten.evidence_gates.vm_shard_derived_decision_only]
// r[impl molten.testing.vm_shard_scope.synthetic_metadata_boundary]
/// Derives a shard decision and evidence scope from observed VM artifacts only.
///
/// Topology, node evidence and the test run must validate together; every node must bind its
/// identity receipt to a passing startup and to its own (never another node's) lifecycle receipts;
/// a multi-node shard needs a verified live send from one observed node to another; and every child
/// workflow the test run names must carry a decodable passing decision. A caller cannot assert a
/// decision or a scope.
pub fn evaluate_vm_shard_run(input: &NixosVmShardRunInput<'_>) -> Result<NixosVmShardRunReceipt> {
    validate_text(FieldCtx("VM shard id"), input.shard_id)?;
    validate_ref_list("VM shard diagnostic log", input.diagnostic_log_refs)?;
    validate_strings("VM shard caveat", input.caveats)?;
    let test_run = parse_test_run(input.test_run_value)?;
    let validation = validate_nixos_vm_evidence(&NixosVmEvidenceInput {
        topology_value: input.topology_value,
        node_evidence_values: input.node_evidence_values,
        test_run_value: input.test_run_value,
        prod_soak_values: &[],
        child_artifact_values: input.child_artifact_values,
        expected_nodes: input.expected_nodes,
        expected_package_ref: None,
        expected_child_refs: &[],
        expected_child_receipts: &[],
    })?;
    let topology = parse_topology(input.topology_value)?;
    let nodes = parse_node_evidence_values(input.node_evidence_values)?;
    let mut diagnostics = validation.diagnostics.clone();
    let mut observation_diagnostics = Vec::new();
    let observations = observe_nodes(&nodes, input.node_receipt_values, &mut observation_diagnostics)?;
    let transport_refs = cross_node_transport(&observations, input.transport_values, &mut observation_diagnostics)?;
    let is_observed = !nodes.is_empty() && observation_diagnostics.is_empty();
    for diagnostic in observation_diagnostics {
        push_diagnostic(&mut diagnostics, diagnostic)?;
    }
    let child_refs = shard_child_diagnostics(&test_run.child_refs, input.child_artifact_values, &mut diagnostics)?;
    shard_input_diagnostics(input, &mut diagnostics)?;
    diagnostics.sort();
    diagnostics.dedup();
    let decision = status(diagnostics.is_empty()).0;
    let evidence_scope = if is_observed && !input.unavailable {
        super::super::NIXOS_VM_SCOPE_EXECUTABLE_VM
    } else {
        super::super::NIXOS_VM_SCOPE_DIAGNOSTIC_ONLY
    };
    let (value, derivation_ref) = shard_run_value(input, &ShardFacts {
        validation: &validation,
        package_ref: &topology.package_ref,
        observations: &observations,
        transport_refs: &transport_refs,
        child_refs: &child_refs,
        diagnostics: &diagnostics,
        decision,
        evidence_scope,
    })?;
    debug_assert!(decision == "pass" || decision == "fail");
    debug_assert!(!derivation_ref.is_empty());
    Ok(NixosVmShardRunReceipt {
        decision: decision.to_string(),
        evidence_scope: evidence_scope.to_string(),
        shard_ref: crate::codec::canonical_hash(&value)?,
        derivation_ref,
        diagnostics,
        value,
    })
}

pub(super) fn shard_input_diagnostics(
    input: &NixosVmShardRunInput<'_>,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<()> {
    if input.unavailable {
        push_diagnostic(diagnostics, format!("vm-shard-unavailable:{}", input.shard_id))?;
    }
    if input.diagnostic_log_refs.is_empty() {
        push_diagnostic(diagnostics, format!("vm-shard-missing-diagnostic-log:{}", input.shard_id))?;
    }
    if input.caveats.is_empty() {
        push_diagnostic(diagnostics, format!("vm-shard-missing-caveat:{}", input.shard_id))?;
    }
    Ok(())
}

pub(super) fn shard_run_value(input: &NixosVmShardRunInput<'_>, facts: &ShardFacts<'_>) -> Result<(IoValue, String)> {
    let mut fields = vec![
        string(super::super::NIXOS_VM_SHARD_RUN_SCHEMA),
        record("decision", vec![string(facts.decision)]),
        record("validation", vec![string(&facts.validation.validation_ref)]),
        record("shard", vec![string(input.shard_id)]),
        record("test-run", vec![string(&facts.validation.test_run_ref)]),
        record("topology", vec![string(&facts.validation.topology_ref)]),
        record("package", vec![string(facts.package_ref)]),
        record("evidence-scope", vec![string(facts.evidence_scope)]),
        record("node-evidence", vec![sequence(
            facts.validation.node_evidence_refs.iter().map(string).collect(),
        )]),
        record("node-observations", vec![sequence(facts.observations.iter().map(observation_value).collect())]),
        record("transport", vec![sequence(facts.transport_refs.iter().map(string).collect())]),
        record("children", vec![sequence(facts.child_refs.iter().map(string).collect())]),
        record("diagnostic-logs", vec![sequence(input.diagnostic_log_refs.iter().map(string).collect())]),
        record("unavailable", vec![crate::codec::bool_value(crate::codec::BooleanAtom::from(
            input.unavailable,
        ))]),
        record("diagnostics", vec![sequence(facts.diagnostics.iter().map(string).collect())]),
        record("caveats", vec![sequence(input.caveats.iter().map(string).collect())]),
    ];
    fields.push(shard_checks_value(&ShardCheckFacts {
        evidence_scope: facts.evidence_scope,
        unavailable: input.unavailable,
        observation_count: facts.observations.len(),
        transport_count: facts.transport_refs.len(),
    }));
    let derivation_ref = shard_derivation_ref(&fields)?;
    fields.push(record("derivation", vec![string(&derivation_ref)]));
    debug_assert_eq!(fields.len(), SHARD_RUN_ARITY);
    debug_assert!(!derivation_ref.is_empty());
    Ok((record("nixos-vm-shard-run-v1", fields), derivation_ref))
}

pub(super) struct ShardCheckFacts<'a> {
    pub(super) evidence_scope: &'a str,
    pub(super) unavailable: bool,
    pub(super) observation_count: usize,
    pub(super) transport_count: usize,
}

/// Checks recomputable from the shard's own fields, so the aggregate can verify them.
pub(super) fn shard_checks_value(facts: &ShardCheckFacts<'_>) -> IoValue {
    let is_executable = facts.evidence_scope == super::super::NIXOS_VM_SCOPE_EXECUTABLE_VM;
    let is_transport_bound = facts.observation_count < 2 || facts.transport_count == CROSS_NODE_TRANSPORT_RECEIPTS;
    record("checks", vec![sequence(vec![
        check_value("decision-derived-not-claimed", CheckState("pass")),
        check_value("node-observations-verified", status(is_executable)),
        check_value("cross-node-transport-bound", status(is_transport_bound)),
        check_value("logs-diagnostic-only", CheckState("pass")),
        check_value("unavailable-is-not-pass", status(!facts.unavailable)),
    ])])
}

/// Canonical ref binding every shard field except the derivation ref itself.
pub(super) fn shard_derivation_ref(fields: &[IoValue]) -> Result<String> {
    crate::codec::canonical_hash(&record("nixos-vm-shard-derivation-v1", vec![sequence(fields.to_vec())]))
}

pub(super) fn observation_value(observation: &NodeObservation) -> IoValue {
    record("node-observation", vec![
        string(&observation.node),
        string(&observation.node_id),
        string(&observation.identity_ref),
        string(&observation.startup_ref),
        string(&observation.health_ref),
        string(&observation.control_loop_ref),
        string(&observation.heartbeat_ref),
    ])
}

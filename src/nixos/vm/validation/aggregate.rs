use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NixosVmAggregateInput<'a> {
    pub topology_ref: &'a str,
    pub package_ref: &'a str,
    pub manifest_ref: &'a str,
    pub required_shard_ids: &'a [String],
    /// Canonical derived `nixos-vm-shard-run-v1` receipts; scopes and decisions are read from them.
    pub shard_values: &'a [IoValue],
    pub caveats: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NixosVmAggregateReceipt {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub aggregate_ref: String,
    pub value: IoValue,
}

// r[impl molten.evidence_gates.vm_shard_derived_decision_only]
// r[impl molten.testing.vm_shard_scope.aggregate_scope_denial]
/// Indexes admitted shard receipts; each shard's decision and scope is read from the receipt, and a
/// legacy, fixture or inconsistent shard receipt is denied with a typed diagnostic.
pub fn evaluate_vm_aggregate(input: &NixosVmAggregateInput<'_>) -> Result<NixosVmAggregateReceipt> {
    validate_strings("VM aggregate required shard", input.required_shard_ids)?;
    validate_strings("VM aggregate caveat", input.caveats)?;
    crate::codec::validate_content_ref(input.topology_ref)?;
    validate_text(FieldCtx("VM aggregate package"), input.package_ref)?;
    crate::codec::validate_content_ref(input.manifest_ref)?;
    if input.shard_values.len() > MAX_VM_VALIDATION_ITEMS {
        return Err(Failure::invalid_harness("VM aggregate shard count exceeds bound"));
    }
    let mut diagnostics = Vec::new();
    let mut shards = Vec::with_capacity(input.shard_values.len());
    for value in input.shard_values {
        match admit_shard_run(value)? {
            ShardAdmission::Admitted(shard) => shards.push(shard),
            ShardAdmission::Denied(diagnostic) => push_diagnostic(&mut diagnostics, diagnostic)?,
        }
    }
    aggregate_diagnostics(input, &shards, &mut diagnostics)?;
    diagnostics.sort();
    diagnostics.dedup();
    let decision = status(diagnostics.is_empty()).0.to_string();
    let is_executable = !shards.is_empty()
        && shards.len() == input.shard_values.len()
        && shards.iter().all(|shard| shard.evidence_scope == super::super::NIXOS_VM_SCOPE_EXECUTABLE_VM);
    let value = record("nixos-vm-multinode-aggregate-v1", vec![
        string(super::super::NIXOS_VM_MULTINODE_AGGREGATE_SCHEMA),
        record("decision", vec![string(&decision)]),
        record("topology", vec![string(input.topology_ref)]),
        record("package", vec![string(input.package_ref)]),
        record("manifest", vec![string(input.manifest_ref)]),
        record("required-shards", vec![sequence(input.required_shard_ids.iter().map(string).collect())]),
        record("shards", vec![sequence(shards.iter().map(|shard| string(&shard.shard_ref)).collect())]),
        record("shard-scopes", vec![sequence(
            shards.iter().map(|shard| string(&shard.evidence_scope)).collect(),
        )]),
        record("diagnostics", vec![sequence(diagnostics.iter().map(string).collect())]),
        record("caveats", vec![sequence(input.caveats.iter().map(string).collect())]),
        record("checks", vec![sequence(vec![
            check_value("child-shards-bound", status(!shards.is_empty())),
            check_value("child-shard-derivations-verified", status(shards.len() == input.shard_values.len())),
            check_value("child-scope-preserved", status(is_executable)),
            check_value("unavailable-not-promoted", status(shards.iter().all(|shard| !shard.unavailable))),
            check_value("logs-diagnostic-only", CheckState("pass")),
        ])]),
    ]);
    debug_assert!(shards.len() <= input.shard_values.len());
    debug_assert!(decision == "pass" || decision == "fail");
    Ok(NixosVmAggregateReceipt {
        decision,
        aggregate_ref: crate::codec::canonical_hash(&value)?,
        diagnostics,
        value,
    })
}

pub(super) fn aggregate_diagnostics(
    input: &NixosVmAggregateInput<'_>,
    shards: &[ParsedShardRun],
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> Result<()> {
    push_if(diagnostics, input.required_shard_ids.is_empty(), "vm-aggregate-missing-required-shards")?;
    let present = shards.iter().map(|shard| shard.shard_id.as_str()).collect::<OrderedSet<_>>();
    for required in input.required_shard_ids {
        if !present.contains(required.as_str()) {
            push_diagnostic(diagnostics, format!("vm-aggregate-missing-shard:{required}"))?;
        }
    }
    for shard in shards {
        if shard.decision != "pass" {
            push_diagnostic(diagnostics, format!("vm-aggregate-denied-shard:{}", shard.shard_id))?;
        }
        if shard.evidence_scope != super::super::NIXOS_VM_SCOPE_EXECUTABLE_VM {
            push_diagnostic(
                diagnostics,
                format!("vm-aggregate-non-executable-platform-scope:{}", shard.evidence_scope),
            )?;
        }
        if shard.unavailable {
            push_diagnostic(diagnostics, format!("vm-aggregate-unavailable-shard:{}", shard.shard_id))?;
        }
        if shard.topology_ref != input.topology_ref {
            push_diagnostic(diagnostics, format!("vm-aggregate-shard-topology-mismatch:{}", shard.shard_id))?;
        }
    }
    debug_assert!(present.len() <= shards.len());
    debug_assert!(!input.topology_ref.is_empty());
    push_if(diagnostics, input.caveats.is_empty(), "vm-aggregate-missing-caveat")
}

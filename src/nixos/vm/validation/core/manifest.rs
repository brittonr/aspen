use super::super::*;

pub(in super::super) fn parse_fault_receipts(values: &[IoValue]) -> Result<Vec<ParsedFaultReceipt>> {
    if values.len() > MAX_VM_VALIDATION_ITEMS {
        return Err(Failure::invalid_harness(format!(
            "VM fault receipt count {} exceeds bound {MAX_VM_VALIDATION_ITEMS}",
            values.len()
        )));
    }
    let mut output = Vec::with_capacity(values.len());
    for value in values {
        output.push(parse_fault_receipt(value)?);
    }
    Ok(output)
}

pub(in super::super) fn parse_fault_receipt(value: &IoValue) -> Result<ParsedFaultReceipt> {
    let receipt = simple_record(value, "nixos-vm-fault-receipt-v1", FAULT_RECEIPT_ARITY)?;
    require_schema(&receipt[FAULT_RECEIPT_SCHEMA_INDEX], VM_FAULT_RECEIPT_SCHEMA, FieldCtx("fault receipt"))?;
    debug_assert_eq!(receipt.fields_iter().count(), FAULT_RECEIPT_ARITY);
    debug_assert!(FAULT_RECEIPT_CAVEATS_INDEX < receipt.fields_iter().count());
    Ok(ParsedFaultReceipt {
        decision: required_record_string(
            &receipt[FAULT_RECEIPT_DECISION_INDEX],
            "decision",
            FieldCtx("fault receipt decision"),
        )?,
        descriptor_ref: required_record_ref(
            &receipt[FAULT_RECEIPT_DESCRIPTOR_INDEX],
            "descriptor",
            FieldCtx("fault descriptor"),
        )?,
        host_support: required_record_string(
            &receipt[FAULT_RECEIPT_HOST_SUPPORT_INDEX],
            "host-support",
            FieldCtx("fault host support"),
        )?,
        pre_fault_refs: required_ref_sequence_record(
            &receipt[FAULT_RECEIPT_PRE_INDEX],
            "pre-fault",
            FieldCtx("fault pre refs"),
        )?,
        injection_refs: required_ref_sequence_record(
            &receipt[FAULT_RECEIPT_INJECTION_INDEX],
            "injection",
            FieldCtx("fault injection refs"),
        )?,
        child_refs: required_ref_sequence_record(
            &receipt[FAULT_RECEIPT_CHILDREN_INDEX],
            "children",
            FieldCtx("fault children"),
        )?,
        post_fault_refs: required_ref_sequence_record(
            &receipt[FAULT_RECEIPT_POST_INDEX],
            "post-fault",
            FieldCtx("fault post refs"),
        )?,
        replay_status: required_record_string(
            &receipt[FAULT_RECEIPT_REPLAY_INDEX],
            "replay-status",
            FieldCtx("fault replay"),
        )?,
        diagnostics: required_string_sequence_record(
            &receipt[FAULT_RECEIPT_DIAGNOSTICS_INDEX],
            "diagnostics",
            FieldCtx("fault diagnostics"),
        )?,
        log_refs: required_ref_sequence_record(&receipt[FAULT_RECEIPT_LOGS_INDEX], "logs", FieldCtx("fault logs"))?,
        caveats: required_string_sequence_record(
            &receipt[FAULT_RECEIPT_CAVEATS_INDEX],
            "caveats",
            FieldCtx("fault caveats"),
        )?,
    })
}

pub(in super::super) fn parse_prod_soaks(values: &[IoValue]) -> Result<Vec<ParsedProdSoakRun>> {
    if values.len() > MAX_VM_VALIDATION_ITEMS {
        return Err(Failure::invalid_harness(format!(
            "VM prod-soak count {} exceeds bound {MAX_VM_VALIDATION_ITEMS}",
            values.len()
        )));
    }
    let mut output = Vec::with_capacity(values.len());
    for value in values {
        output.push(parse_prod_soak_run(value)?);
    }
    Ok(output)
}

pub(in super::super) fn parse_prod_soak_run(value: &IoValue) -> Result<ParsedProdSoakRun> {
    let run = value
        .collect_simple_record("prod-soak-run-v1", None)
        .ok_or_else(|| Failure::invalid_harness("expected prod-soak-run-v1 receipt"))?;
    require_schema(&run[0], crate::codec::PROD_SOAK_RUN_SCHEMA, FieldCtx("prod soak run"))?;
    debug_assert!(run.fields_iter().count() > 0);
    debug_assert!(SOAK_RUN_CAVEATS_INDEX < run.fields_iter().count());
    Ok(ParsedProdSoakRun {
        decision: required_record_string(&run[SOAK_RUN_DECISION_INDEX], "decision", FieldCtx("prod soak decision"))?,
        topology_ref: required_record_ref(&run[SOAK_RUN_TOPOLOGY_INDEX], "topology", FieldCtx("prod soak topology"))?,
        node_evidence_refs: required_ref_sequence_record(
            &run[SOAK_RUN_NODE_EVIDENCE_INDEX],
            "node-evidence",
            FieldCtx("prod soak nodes"),
        )?,
        replay_status: required_record_string(
            &run[SOAK_RUN_REPLAY_INDEX],
            "replay-status",
            FieldCtx("prod soak replay status"),
        )?,
        caveats: required_string_sequence_record(
            &run[SOAK_RUN_CAVEATS_INDEX],
            "caveats",
            FieldCtx("prod soak caveats"),
        )?,
    })
}

pub(in super::super) fn vm_evidence_value(input: ValueInput<'_>) -> Result<IoValue> {
    crate::codec::validate_content_ref(input.topology_ref)?;
    crate::codec::validate_content_ref(input.test_run_ref)?;
    validate_ref_list("node evidence", input.node_evidence_refs)?;
    validate_ref_list("prod soak", input.prod_soak_refs)?;
    validate_ref_list("child artifact", input.child_artifact_refs)?;
    validate_decision(input.decision)?;
    validate_strings("validation diagnostic", input.diagnostics)?;
    debug_assert!(!input.decision.is_empty());
    debug_assert!(!input.topology_ref.is_empty());
    Ok(record("nixos-vm-evidence-validation-v1", vec![
        string(VM_EVIDENCE_VALIDATION_SCHEMA),
        record("decision", vec![string(input.decision)]),
        record("topology", vec![string(input.topology_ref)]),
        record("node-evidence", vec![sequence(input.node_evidence_refs.iter().map(string).collect())]),
        record("test-run", vec![string(input.test_run_ref)]),
        record("prod-soak", vec![sequence(input.prod_soak_refs.iter().map(string).collect())]),
        record("child-artifacts", vec![sequence(input.child_artifact_refs.iter().map(string).collect())]),
        record("diagnostics", vec![sequence(input.diagnostics.iter().map(string).collect())]),
        record("checks", vec![sequence(vec![
            check_value("canonical-receipts-parsed", CheckState("pass")),
            check_value("topology-bound", status(input.decision == "pass")),
            check_value("logs-diagnostic-only", CheckState("pass")),
            check_value("evidence-does-not-grant-authority", CheckState("pass")),
            check_value("child-receipts-bound", status(input.decision == "pass")),
        ])]),
    ]))
}

pub(in super::super) struct FaultDecision<'a>(pub(in super::super) &'a str);

pub(in super::super) fn vm_fault_value(
    decision: FaultDecision<'_>,
    topology_ref: &str,
    descriptor_refs: &[String],
    receipt_refs: &[String],
    diagnostics: &[String],
) -> Result<IoValue> {
    crate::codec::validate_content_ref(topology_ref)?;
    validate_ref_list("fault descriptor", descriptor_refs)?;
    validate_ref_list("fault receipt", receipt_refs)?;
    validate_strings("fault validation diagnostic", diagnostics)?;
    debug_assert!(!decision.0.is_empty());
    debug_assert!(!topology_ref.is_empty());
    Ok(record("nixos-vm-fault-validation-v1", vec![
        string(VM_FAULT_VALIDATION_SCHEMA),
        record("decision", vec![string(decision.0)]),
        record("topology", vec![string(topology_ref)]),
        record("descriptors", vec![sequence(descriptor_refs.iter().map(string).collect())]),
        record("receipts", vec![sequence(receipt_refs.iter().map(string).collect())]),
        record("diagnostics", vec![sequence(diagnostics.iter().map(string).collect())]),
        record("checks", vec![sequence(vec![
            check_value("descriptor-topology-bound", status(!diagnostics.iter().any(|item| item.contains("topology")))),
            check_value(
                "unsupported-is-not-pass",
                status(!diagnostics.iter().any(|item| item.contains("unavailable"))),
            ),
            check_value("logs-diagnostic-only", CheckState("pass")),
            check_value("canonical-fault-receipts-parsed", CheckState("pass")),
        ])]),
    ]))
}

pub(in super::super) fn canonical_refs(values: &[IoValue]) -> Result<Vec<String>> {
    let mut refs = Vec::with_capacity(values.len());
    for value in values {
        refs.push(crate::codec::canonical_hash(value)?);
    }
    Ok(refs)
}

pub(in super::super) fn validate_manifest_entries(entries: &[VmEvidenceManifestEntry]) -> Result<()> {
    if entries.is_empty() {
        return Err(Failure::invalid_harness("VM evidence manifest requires entries"));
    }
    if entries.len() > MAX_VM_VALIDATION_ITEMS {
        return Err(Failure::invalid_harness(format!(
            "VM evidence manifest entry count {} exceeds bound {MAX_VM_VALIDATION_ITEMS}",
            entries.len()
        )));
    }
    let mut paths = OrderedSet::new();
    for entry in entries {
        validate_text(FieldCtx("manifest path"), &entry.path)?;
        validate_text(FieldCtx("manifest kind"), &entry.kind)?;
        crate::codec::validate_content_ref(&entry.content_ref)?;
        if !paths.insert(entry.path.as_str()) {
            return Err(Failure::invalid_harness(format!("duplicate VM evidence manifest path {}", entry.path)));
        }
    }
    debug_assert_eq!(paths.len(), entries.len());
    debug_assert!(!entries.is_empty());
    Ok(())
}

pub(in super::super) fn validate_required_artifacts(
    required_artifacts: &[VmEvidenceManifestRequiredArtifact],
) -> Result<()> {
    if required_artifacts.len() > MAX_VM_VALIDATION_ITEMS {
        return Err(Failure::invalid_harness(format!(
            "VM required artifact count {} exceeds bound {MAX_VM_VALIDATION_ITEMS}",
            required_artifacts.len()
        )));
    }
    for artifact in required_artifacts {
        validate_text(FieldCtx("required artifact kind"), &artifact.kind)?;
        crate::codec::validate_content_ref(&artifact.content_ref)?;
    }
    Ok(())
}

pub(in super::super) fn manifest_closure_diagnostics(
    entries: &[VmEvidenceManifestEntry],
    required_artifacts: &[VmEvidenceManifestRequiredArtifact],
) -> Result<Vec<String>> {
    validate_manifest_entries(entries)?;
    validate_required_artifacts(required_artifacts)?;
    let mut diagnostics = Vec::new();
    let mut semantic_artifacts = OrderedSet::new();
    let entries_by_ref = entries.iter().map(|entry| (entry.content_ref.as_str(), entry)).collect::<OrderedMap<_, _>>();
    for entry in entries {
        if !semantic_artifacts.insert((entry.kind.as_str(), entry.content_ref.as_str())) {
            push_diagnostic(
                &mut diagnostics,
                format!("duplicate-semantic-artifact:{}:{}", entry.kind, entry.content_ref),
            )?;
        }
    }
    for required in required_artifacts {
        let Some(entry) = entries_by_ref.get(required.content_ref.as_str()) else {
            push_diagnostic(
                &mut diagnostics,
                format!("required-artifact-missing:{}:{}", required.kind, required.content_ref),
            )?;
            continue;
        };
        push_if(&mut diagnostics, entry.kind != required.kind, "required-artifact-kind-mismatch")?;
        push_if(&mut diagnostics, entry.diagnostic_only, "required-artifact-only-present-as-diagnostic")?;
    }
    debug_assert!(semantic_artifacts.len() <= entries.len());
    debug_assert!(entries_by_ref.len() <= entries.len());
    Ok(diagnostics)
}

pub(in super::super) fn manifest_entry_values(entries: &[VmEvidenceManifestEntry]) -> Result<Vec<IoValue>> {
    let mut values = Vec::with_capacity(entries.len());
    for entry in entries {
        values.push(record("artifact", vec![
            record("path", vec![string(&entry.path)]),
            record("kind", vec![string(&entry.kind)]),
            record("ref", vec![string(&entry.content_ref)]),
            record("diagnostic-only", vec![crate::codec::bool_value(crate::codec::BooleanAtom::from(
                entry.diagnostic_only,
            ))]),
        ]));
    }
    Ok(values)
}

pub(in super::super) fn required_artifact_values(
    required_artifacts: &[VmEvidenceManifestRequiredArtifact],
) -> Result<Vec<IoValue>> {
    let mut values = Vec::with_capacity(required_artifacts.len());
    for artifact in required_artifacts {
        validate_text(FieldCtx("required artifact kind"), &artifact.kind)?;
        crate::codec::validate_content_ref(&artifact.content_ref)?;
        values.push(record("required-artifact", vec![
            record("kind", vec![string(&artifact.kind)]),
            record("ref", vec![string(&artifact.content_ref)]),
        ]));
    }
    Ok(values)
}

pub(in super::super) fn has_authoritative_entries(entries: &[VmEvidenceManifestEntry]) -> bool {
    entries.iter().any(|entry| !entry.diagnostic_only)
}

pub(in super::super) fn has_diagnostic_entries(entries: &[VmEvidenceManifestEntry]) -> bool {
    entries.iter().any(|entry| entry.diagnostic_only)
}

//! Identity, record, metadata, condition, watch, reconcile, and admission encodings against their
//! oracles.

use super::*;

fn io_symbol(name: &'static str) -> IoValue {
    molten_preserves_shell::symbol(name)
}

fn sample_record() -> ResourceRecord {
    let mut labels = std::collections::BTreeMap::new();
    labels.insert("app".to_string(), "my-app".to_string());
    let mut annotations = std::collections::BTreeMap::new();
    annotations.insert("note".to_string(), "free text".to_string());
    let record = ResourceRecord {
        resource_type: "molten.test.service.v1".to_string(),
        resource_ref: ref_for("resource"),
        scope_ref: ref_for("scope"),
        name: "my-service".to_string(),
        generation: 3,
        desired_ref: ref_for("desired"),
        observed_ref: Some(ref_for("observed")),
        metadata: ResourceMetadata {
            labels,
            annotations,
            owner_refs: vec![OwnerRef {
                resource_ref: ref_for("owner"),
                resource_type: "molten.test.parent.v1".to_string(),
                block_delete_on_deletion: true,
            }],
            finalizers: vec!["controller-cleanup".to_string()],
            evidence_refs: vec![ref_for("metadata-evidence")],
        },
        evidence_refs: vec![ref_for("evidence")],
    };
    debug_assert!(!record.metadata.labels.is_empty());
    debug_assert!(!record.metadata.annotations.is_empty());
    record
}

fn metadata_oracle(metadata: &ResourceMetadata) -> IoValue {
    let pairs = |label: &'static str, entries: &std::collections::BTreeMap<String, String>| {
        io_sequence(
            entries
                .iter()
                .map(|(key, value)| io_record(label, vec![io_string(key), io_string(value)]))
                .collect(),
        )
    };
    let owners: Vec<_> = metadata
        .owner_refs
        .iter()
        .map(|owner| {
            io_record("owner-ref", vec![
                io_string(&owner.resource_ref),
                io_string(&owner.resource_type),
                molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(
                    owner.block_delete_on_deletion,
                )),
            ])
        })
        .collect();
    debug_assert_eq!(owners.len(), metadata.owner_refs.len());
    let fields = vec![
        io_record("labels", vec![pairs("label", &metadata.labels)]),
        io_record("annotations", vec![pairs("annotation", &metadata.annotations)]),
        io_record("owner-refs", vec![io_sequence(owners)]),
        io_record("finalizers", vec![io_strings(&metadata.finalizers)]),
        io_strings(&metadata.evidence_refs),
    ];
    debug_assert_eq!(fields.len(), 5);
    io_record("resource-metadata-v1", fields)
}

#[test]
fn identity_record_and_condition_bytes_match_the_iovalue_oracle() {
    let identity = ResourceIdentity {
        resource_type: "molten.test.service.v1".to_string(),
        scope_ref: ref_for("scope"),
        scoped_name: "my-service".to_string(),
    };
    let identity_oracle = io_record("resource-identity-v1", vec![
        io_string(&identity.resource_type),
        io_string(&identity.scope_ref),
        io_string(&identity.scoped_name),
    ]);
    assert_same_bytes(&identity.to_value(), &identity_oracle);
    assert_eq!(
        identity.canonical_ref(),
        molten_preserves_shell::canonical_hash(&identity_oracle).expect("identity ref")
    );
    let record = sample_record();
    let record_oracle = io_record("resource-record-v1", vec![
        io_string(&record.resource_type),
        io_string(&record.resource_ref),
        io_string(&record.scope_ref),
        io_string(&record.name),
        io_u64(record.generation),
        io_string(&record.desired_ref),
        io_optional_ref(record.observed_ref.as_deref()),
        metadata_oracle(&record.metadata),
        io_strings(&record.evidence_refs),
    ]);
    assert_same_bytes(&resource_record_to_value(&record), &record_oracle);
    let condition = StatusCondition {
        observed_generation: 2,
        condition_type: "Ready".to_string(),
        status: ConditionStatus::Unknown,
        reason: "Probing".to_string(),
        severity: ConditionSeverity::Warning,
        message: "waiting".to_string(),
        evidence_refs: vec![ref_for("condition-evidence")],
        observed_state_ref: None,
    };
    let condition_oracle = io_record("resource-condition-v1", vec![
        io_u64(condition.observed_generation),
        io_string(&condition.condition_type),
        io_symbol(condition.status.as_str()),
        io_string(&condition.reason),
        io_symbol(condition.severity.as_str()),
        io_string(&condition.message),
        io_strings(&condition.evidence_refs),
        io_optional_ref(None),
    ]);
    assert_same_bytes(&status_condition_to_value(&condition), &condition_oracle);
}

#[test]
fn watch_and_reconcile_bytes_match_the_iovalue_oracle() {
    let event = WatchEvent {
        resource_ref: ref_for("resource"),
        resource_type: "molten.test.v1".to_string(),
        scope_ref: ref_for("scope"),
        generation: 4,
        kind: WatchEventKind::Deleted,
        prior_cursor: RevisionCursor::new(7),
        next_cursor: RevisionCursor::new(8),
        admission_receipt_refs: vec![ref_for("admission")],
        selector_refs: Vec::new(),
        observer_authority_refs: vec![ref_for("observer")],
        event_body_ref: ref_for("body"),
        evidence_refs: Vec::new(),
    };
    let event_oracle = io_record("watch-event-v1", vec![
        io_string(&event.resource_ref),
        io_string(&event.resource_type),
        io_string(&event.scope_ref),
        io_u64(event.generation),
        io_string(event.kind.as_str()),
        io_u64(7),
        io_u64(8),
        io_strings(&event.admission_receipt_refs),
        io_strings(&event.selector_refs),
        io_strings(&event.observer_authority_refs),
        io_string(&event.event_body_ref),
        io_strings(&event.evidence_refs),
    ]);
    assert_same_bytes(&watch_event_to_value(&event), &event_oracle);
    let receipt = ReconcileReceipt {
        resource_ref: ref_for("resource"),
        generation: 2,
        plan_ref: ref_for("plan"),
        admission_refs: vec![ref_for("admission")],
        effect_refs: vec![ref_for("effect")],
        status_update_ref: Some(ref_for("status")),
        canonical_ref: None,
    };
    let receipt_oracle = io_record("reconcile-receipt-v1", vec![
        io_string(&receipt.resource_ref),
        io_u64(receipt.generation),
        io_string(&receipt.plan_ref),
        io_strings(&receipt.admission_refs),
        io_strings(&receipt.effect_refs),
        io_optional_ref(receipt.status_update_ref.as_deref()),
        io_optional_ref(None),
    ]);
    assert_same_bytes(&reconcile_receipt_to_value(&receipt), &receipt_oracle);
}

#[test]
fn admission_receipt_and_commit_plan_match_the_iovalue_oracle() {
    let evidence = |label: &str| {
        Some(PhaseEvidence {
            evidence_refs: vec![ref_for(label)],
        })
    };
    let input = AdmissionChainInput {
        operation: ResourceOperation::Delete,
        resource_ref: ref_for("resource"),
        candidate_ref: ref_for("candidate"),
        envelope_decode_passed: evidence("env"),
        schema_validation_passed: evidence("schema"),
        authority_preflight_passed: evidence("authority"),
        defaulting_evidence: None,
        mutation_evidence: None,
        final_validation_passed: evidence("final"),
        policy_evidence_gates: vec![ref_for("policy")],
    };
    let result = evaluate_admission_chain(&input);
    let plan_oracle = io_record("resource-commit-plan-v1", vec![
        io_string("admission-pass"),
        io_string(&input.resource_ref),
        io_string(&input.candidate_ref),
    ]);
    let plan_ref = molten_preserves_shell::canonical_hash(&plan_oracle).expect("plan ref");
    assert_eq!(result.commit_plan_ref.as_deref(), Some(plan_ref.as_str()));
    let diagnostics = |values: &[String]| io_record("diagnostics", vec![io_strings(values)]);
    let phases = result.phase_results.iter().map(|phase| {
        io_record("admission-phase", vec![
            io_symbol(phase.phase.as_str()),
            io_symbol(phase.decision.as_str()),
            io_strings(&phase.evidence_refs),
            diagnostics(&phase.diagnostics),
        ])
    });
    let receipt_oracle = io_record("resource-admission-receipt-v1", vec![
        io_symbol(result.operation.as_str()),
        molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(result.pass)),
        io_record("phases", vec![io_sequence(phases.collect())]),
        io_optional_ref(Some(&plan_ref)),
        diagnostics(&result.diagnostics),
    ]);
    assert_same_bytes(&admission_chain_result_to_value(&result), &receipt_oracle);
}

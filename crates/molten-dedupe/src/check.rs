use super::*;

pub fn classify_idempotency_decision(input: DecisionLawInput<'_>) -> Result<IdempotencyDecisionLaw> {
    validate_refs(input.evidence_refs, "delivery decision evidence ref")?;
    if let Some(entry) = input.existing_entry {
        return Ok(prior_entry_law(entry, input.operation, input.evidence_refs));
    }
    if input.operation.sequence < input.window.next_sequence {
        return Ok(IdempotencyDecisionLaw {
            kind: IdempotencyDecisionKind::Stale,
            prior_receipt_ref: None,
            prior_semantic_result_ref: None,
            diagnostics: vec![format!(
                "delivery sequence {} is stale for window next {}",
                input.operation.sequence, input.window.next_sequence
            )],
            should_commit_side_effect: false,
        });
    }
    if input.operation.sequence > input.window.next_sequence {
        let kind = match input.gap_policy {
            GapPolicy::Deny => IdempotencyDecisionKind::Gap,
            GapPolicy::Retry => IdempotencyDecisionKind::Retry,
        };
        return Ok(IdempotencyDecisionLaw {
            kind,
            prior_receipt_ref: None,
            prior_semantic_result_ref: None,
            diagnostics: vec![format!(
                "delivery sequence {} leaves gap before expected {}",
                input.operation.sequence, input.window.next_sequence
            )],
            should_commit_side_effect: false,
        });
    }
    Ok(IdempotencyDecisionLaw {
        kind: IdempotencyDecisionKind::First,
        prior_receipt_ref: None,
        prior_semantic_result_ref: None,
        diagnostics: Vec::new(),
        should_commit_side_effect: true,
    })
}

/// A repeat of one operation is a duplicate when every binding field matches,
/// and a conflict when any of them changed.
fn prior_entry_law(entry: &DedupEntry, operation: &OperationId, evidence_refs: &[String]) -> IdempotencyDecisionLaw {
    let has_same_operation = entry.operation_ref == operation.operation_ref;
    let has_same_payload = entry.payload_ref == operation.payload_ref;
    let has_same_evidence = entry.evidence_refs == evidence_refs;
    if has_same_operation && has_same_payload && has_same_evidence {
        IdempotencyDecisionLaw {
            kind: IdempotencyDecisionKind::Duplicate,
            prior_receipt_ref: Some(entry.first_receipt_ref.clone()),
            prior_semantic_result_ref: entry.semantic_result_ref.clone(),
            diagnostics: Vec::new(),
            should_commit_side_effect: false,
        }
    } else {
        IdempotencyDecisionLaw {
            kind: IdempotencyDecisionKind::Conflict,
            prior_receipt_ref: Some(entry.first_receipt_ref.clone()),
            prior_semantic_result_ref: None,
            diagnostics: vec!["delivery operation sequence reused with different payload or evidence".to_string()],
            should_commit_side_effect: false,
        }
    }
}

pub fn check(input: CheckInput<'_>) -> Result<Decision> {
    let root = molten_local_materialization::local_store::DeliveryStoreRoot::open(input.root)?;
    check_request(&root, input.request())
}

pub fn check_with_root(input: CapabilityCheckInput<'_>) -> Result<Decision> {
    check_request(input.root, input.request)
}

fn check_request(
    root: &molten_local_materialization::local_store::DeliveryStoreRoot,
    input: CheckRequest<'_>,
) -> Result<Decision> {
    let operation = validated_check_operation(input)?;
    let db = ensure_store_tables_with_root(root)?;
    check_operation_in_store(&db, input, operation, None)
}

pub(super) fn validated_check_operation(input: CheckRequest<'_>) -> Result<OperationId> {
    validate_scope_profile(input.scope_profile)?;
    require_ref(input.scope_ref, molten_preserves_shell::FieldLabel("delivery scope ref"))?;
    validate_refs(input.policy_refs, "delivery policy ref")?;
    validate_refs(input.evidence_refs, "delivery evidence ref")?;
    if let Some(result_ref) = input.semantic_result_ref {
        require_ref(result_ref, molten_preserves_shell::FieldLabel("delivery semantic result ref"))?;
    }
    derive_operation_id(OperationIdInput {
        scope_ref: input.scope_ref.to_owned(),
        producer: input.producer.to_owned(),
        consumer: input.consumer.to_owned(),
        sequence: input.sequence,
        intent: input.intent.to_owned(),
        payload_ref: input.payload_ref.to_owned(),
        policy_refs: input.policy_refs.to_vec(),
    })
}

pub(super) fn check_operation_in_store(
    db: &redb::Database,
    input: CheckRequest<'_>,
    operation: OperationId,
    publication_metadata: Option<&IoValue>,
) -> Result<Decision> {
    let dedup_key = dedup_key_ref(&operation)?;
    let existing_entry = read_entry_from_store(db, &dedup_key)?;
    let scope = ScopeRefInput {
        profile: input.scope_profile,
        scope_name: input.scope_ref,
    };
    let current_window = read_or_create_window(db, scope, input.policy_refs)?;
    let law = classify_idempotency_decision(DecisionLawInput {
        operation: &operation,
        window: &current_window,
        existing_entry: existing_entry.as_ref(),
        evidence_refs: input.evidence_refs,
        gap_policy: input.gap_policy,
    })?;
    match law.kind {
        IdempotencyDecisionKind::First => first_decision(
            FirstDecisionInput {
                request: input,
                publication_metadata,
            },
            db,
            operation,
            current_window,
            dedup_key,
        ),
        IdempotencyDecisionKind::Duplicate | IdempotencyDecisionKind::Conflict => {
            let entry = existing_entry.ok_or_else(|| {
                Failure::invalid_harness("delivery idempotency invariant violated: duplicate/conflict without entry")
            })?;
            duplicate_or_conflict_decision(db, operation, current_window, entry, &law)
        }
        IdempotencyDecisionKind::Stale | IdempotencyDecisionKind::Gap | IdempotencyDecisionKind::Retry => {
            suppressed_decision_from_law(db, operation, current_window, &law)
        }
    }
}

pub fn read_idempotency_receipt(root: &std::path::Path, receipt_ref: &str) -> Result<IoValue> {
    require_ref(receipt_ref, molten_preserves_shell::FieldLabel("delivery idempotency receipt ref"))?;
    let db = ensure_store_tables(root)?;
    let read_txn = db.begin_read().map_err(store_error)?;
    let table = read_txn.open_table(STORE_RECEIPTS).map_err(store_error)?;
    let Some(bytes) = table.get(receipt_ref).map_err(store_error)? else {
        return Err(Failure::invalid_harness(format!("unknown delivery idempotency receipt {receipt_ref}")));
    };
    molten_preserves_shell::parse_canonical_bytes(bytes.value())
}

pub fn retry_receipt_value(operation: &OperationId, window: &Window, diagnostics: &[String]) -> Result<IoValue> {
    validate_diagnostics(diagnostics)?;
    Ok(record("retry-receipt-v1", vec![
        string(molten_preserves_shell::DELIVERY_RETRY_RECEIPT_SCHEMA),
        record("operation", vec![string(&operation.operation_ref)]),
        record("scope", vec![string(&operation.scope_ref)]),
        record("window", vec![string(&window.window_ref)]),
        record("retry-after-sequence", vec![molten_preserves_shell::u64_value(window.next_sequence)]),
        record("diagnostics", vec![strings_sequence(diagnostics)]),
        checks_value(&[("retry-before-side-effects", "pass"), ("sequence-window-bound", "pass")]),
    ]))
}

pub fn parse_receipt(value: &IoValue) -> Result<Receipt> {
    let fields = value
        .collect_simple_record("delivery-idempotency-receipt-v1", Some(10))
        .ok_or_else(|| Failure::invalid_harness("expected <delivery-idempotency-receipt-v1 ...>"))?;
    require_schema(
        &fields[0],
        molten_preserves_shell::DELIVERY_IDEMPOTENCY_RECEIPT_SCHEMA,
        molten_preserves_shell::FieldLabel("delivery idempotency receipt schema"),
    )?;
    let decision = record_string(&fields[1], "decision")?;
    validate_decision(&decision)?;
    let side_effect = record_string(&fields[7], "side-effect")?;
    validate_side_effect(&side_effect)?;
    let label = molten_preserves_shell::FieldLabel("delivery idempotency receipt");
    require_check(&parse_checks(&fields[9])?, "dedup-before-commit", label)?;
    Ok(Receipt {
        receipt_ref: molten_preserves_shell::canonical_hash(value)?,
        decision,
        operation_ref: record_ref(&fields[2], "operation")?,
        scope_ref: record_ref(&fields[3], "scope")?,
        window_ref: record_ref(&fields[4], "window")?,
        prior_receipt_ref: record_optional_ref(&fields[5], "prior")?,
        semantic_result_ref: record_optional_ref(&fields[6], "semantic-result")?,
        side_effect,
        diagnostics: record_string_sequence(&fields[8], "diagnostics")?,
        value: value.clone(),
    })
}

pub fn parse_dedup_entry(value: &IoValue) -> Result<DedupEntry> {
    let fields = value
        .collect_simple_record("dedup-entry-v1", Some(13))
        .ok_or_else(|| Failure::invalid_harness("expected <dedup-entry-v1 ...>"))?;
    let schema_label = molten_preserves_shell::FieldLabel("delivery dedup entry schema");
    require_schema(&fields[0], molten_preserves_shell::DELIVERY_DEDUP_ENTRY_SCHEMA, schema_label)?;
    let check_label = molten_preserves_shell::FieldLabel("delivery dedup entry");
    require_check(&parse_checks(&fields[12])?, "first-receipt-bound", check_label)?;
    Ok(DedupEntry {
        entry_ref: molten_preserves_shell::canonical_hash(value)?,
        dedup_key: record_ref(&fields[1], "dedup-key")?,
        operation_ref: record_ref(&fields[2], "operation")?,
        scope_ref: record_ref(&fields[3], "scope")?,
        producer: record_string(&fields[4], "producer")?,
        consumer: record_string(&fields[5], "consumer")?,
        sequence: record_u64(&fields[6], "sequence")?,
        intent: record_string(&fields[7], "intent")?,
        payload_ref: record_ref(&fields[8], "payload")?,
        semantic_result_ref: record_optional_ref(&fields[9], "semantic-result")?,
        first_receipt_ref: record_ref(&fields[10], "first-receipt")?,
        evidence_refs: record_ref_sequence(&fields[11], "evidence")?,
        value: value.clone(),
    })
}

pub fn summary(value: &IoValue) -> Result<String> {
    if let Ok(operation) = parse_operation_id(value) {
        return Ok(format!(
            "delivery operation ref={} scope={} producer={} consumer={} sequence={} intent={} payload={}",
            operation.operation_ref,
            operation.scope_ref,
            operation.producer,
            operation.consumer,
            operation.sequence,
            operation.intent,
            operation.payload_ref
        ));
    }
    if let Ok(window) = parse_window(value) {
        return Ok(format!(
            "delivery window ref={} scope={} profile={} next_sequence={} lowest_retained={} retention_refs={}",
            window.window_ref,
            window.scope_ref,
            window.scope_profile,
            window.next_sequence,
            window.lowest_retained,
            window.retention_refs.len()
        ));
    }
    if let Ok(entry) = parse_dedup_entry(value) {
        return Ok(format!(
            "delivery dedup entry ref={} operation={} scope={} sequence={} first_receipt={} evidence_refs={}",
            entry.entry_ref,
            entry.operation_ref,
            entry.scope_ref,
            entry.sequence,
            entry.first_receipt_ref,
            entry.evidence_refs.len()
        ));
    }
    if let Ok(receipt) = parse_receipt(value) {
        return Ok(format!(
            "delivery idempotency receipt ref={} decision={} operation={} scope={} side_effect={} diagnostics={}",
            receipt.receipt_ref,
            receipt.decision,
            receipt.operation_ref,
            receipt.scope_ref,
            receipt.side_effect,
            receipt.diagnostics.len()
        ));
    }
    if let Some(fields) = value.collect_simple_record("retry-receipt-v1", Some(7)) {
        require_schema(
            &fields[0],
            molten_preserves_shell::DELIVERY_RETRY_RECEIPT_SCHEMA,
            molten_preserves_shell::FieldLabel("delivery retry receipt schema"),
        )?;
        let label = molten_preserves_shell::FieldLabel("delivery retry receipt");
        require_check(&parse_checks(&fields[6])?, "retry-before-side-effects", label)?;
        return Ok(format!(
            "delivery retry receipt ref={} operation={} scope={} retry_after_sequence={} diagnostics={}",
            molten_preserves_shell::canonical_hash(value)?,
            record_ref(&fields[1], "operation")?,
            record_ref(&fields[2], "scope")?,
            record_u64(&fields[4], "retry-after-sequence")?,
            record_string_sequence(&fields[5], "diagnostics")?.len()
        ));
    }
    Err(Failure::invalid_harness("unsupported delivery artifact"))
}

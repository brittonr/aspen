use super::*;

pub(super) fn suppressed_decision_from_law(
    db: &redb::Database,
    operation: OperationId,
    window: Window,
    law: &IdempotencyDecisionLaw,
) -> Result<Decision> {
    let result = suppressed_decision(db, operation, window, law.kind.as_str(), law.diagnostics.clone())?;
    if matches!(law.kind, IdempotencyDecisionKind::Retry) {
        let retry_value = retry_receipt_value(&result.operation, &result.window, &result.receipt.diagnostics)?;
        let retry_ref = molten_preserves_shell::canonical_hash(&retry_value)?;
        store_raw_receipt(db, &retry_ref, &retry_value)?;
    }
    Ok(result)
}

pub(super) fn suppressed_decision(
    db: &redb::Database,
    operation: OperationId,
    window: Window,
    decision: &str,
    diagnostics: Vec<String>,
) -> Result<Decision> {
    let receipt_value = idempotency_receipt_value(IdempotencyReceiptValueInput {
        decision,
        operation_ref: &operation.operation_ref,
        scope_ref: &operation.scope_ref,
        window_ref: &window.window_ref,
        prior_receipt_ref: None,
        semantic_result_ref: None,
        side_effect: "suppress",
        diagnostics: &diagnostics,
        checks: &[
            ("dedup-before-commit", "pass"),
            ("sequence-window-bound", "pass"),
            ("no-side-effects", "pass"),
        ],
    })?;
    let receipt = parse_receipt(&receipt_value)?;
    store_receipt(db, &receipt)?;
    Ok(Decision {
        operation,
        window,
        receipt,
        entry: None,
        should_commit_side_effect: false,
        prior_semantic_result_ref: None,
    })
}

pub(super) fn read_or_create_window(
    db: &redb::Database,
    scope: ScopeRefInput<'_>,
    retention_refs: &[String],
) -> Result<Window> {
    let read_txn = db.begin_read().map_err(store_error)?;
    let windows = read_txn.open_table(STORE_WINDOWS).map_err(store_error)?;
    if let Some(bytes) = windows.get(scope.scope_name).map_err(store_error)? {
        return parse_window(&molten_preserves_shell::parse_canonical_bytes(bytes.value())?);
    }
    drop((windows, read_txn));
    let value = window_value(WindowValueInput {
        scope_profile: scope.profile,
        scope_ref: scope.scope_name,
        next_sequence: 1,
        lowest_retained: 1,
        retention_refs,
    })?;
    let window = parse_window(&value)?;
    let write_txn = db.begin_write().map_err(store_error)?;
    {
        let bytes = molten_preserves_shell::canonical_bytes(&window.value)?;
        let mut windows = write_txn.open_table(STORE_WINDOWS).map_err(store_error)?;
        windows.insert(scope.scope_name, bytes.as_slice()).map_err(store_error)?;
    }
    write_txn.commit().map_err(store_error)?;
    Ok(window)
}

pub(super) fn read_entry_from_store(db: &redb::Database, dedup_key: &str) -> Result<Option<DedupEntry>> {
    let read_txn = db.begin_read().map_err(store_error)?;
    let entries = read_txn.open_table(STORE_ENTRIES).map_err(store_error)?;
    let Some(bytes) = entries.get(dedup_key).map_err(store_error)? else {
        return Ok(None);
    };
    let value = molten_preserves_shell::parse_canonical_bytes(bytes.value())?;
    parse_dedup_entry(&value).map(Some)
}

pub(super) fn store_first_decision(
    db: &redb::Database,
    window: &Window,
    entry: &DedupEntry,
    receipt: &Receipt,
    publication_metadata: Option<&IoValue>,
) -> Result<()> {
    let write_txn = db.begin_write().map_err(store_error)?;
    {
        let mut windows = write_txn.open_table(STORE_WINDOWS).map_err(store_error)?;
        let window_bytes = molten_preserves_shell::canonical_bytes(&window.value)?;
        windows.insert(window.scope_ref.as_str(), window_bytes.as_slice()).map_err(store_error)?;
    }
    {
        let mut entries = write_txn.open_table(STORE_ENTRIES).map_err(store_error)?;
        let entry_bytes = molten_preserves_shell::canonical_bytes(&entry.value)?;
        entries.insert(entry.dedup_key.as_str(), entry_bytes.as_slice()).map_err(store_error)?;
    }
    {
        let mut receipts = write_txn.open_table(STORE_RECEIPTS).map_err(store_error)?;
        let receipt_bytes = molten_preserves_shell::canonical_bytes(&receipt.value)?;
        receipts.insert(receipt.receipt_ref.as_str(), receipt_bytes.as_slice()).map_err(store_error)?;
    }
    {
        let mut pins = write_txn.open_table(STORE_PINS).map_err(store_error)?;
        pins.insert(entry.operation_ref.as_str(), entry.entry_ref.as_bytes()).map_err(store_error)?;
        pins.insert(window.scope_ref.as_str(), window.window_ref.as_bytes()).map_err(store_error)?;
    }
    if let Some(metadata) = publication_metadata {
        insert_publication_intent(&write_txn, entry, metadata)?;
    }
    write_txn.commit().map_err(store_error)
}

pub(super) fn store_receipt(db: &redb::Database, receipt: &Receipt) -> Result<()> {
    store_raw_receipt(db, &receipt.receipt_ref, &receipt.value)
}

pub(super) fn store_raw_receipt(db: &redb::Database, receipt_ref: &str, receipt_value: &IoValue) -> Result<()> {
    let write_txn = db.begin_write().map_err(store_error)?;
    {
        let mut receipts = write_txn.open_table(STORE_RECEIPTS).map_err(store_error)?;
        let bytes = molten_preserves_shell::canonical_bytes(receipt_value)?;
        receipts.insert(receipt_ref, bytes.as_slice()).map_err(store_error)?;
    }
    write_txn.commit().map_err(store_error)
}

pub(super) fn dedup_entry_value(input: DedupEntryValueInput<'_>) -> Result<IoValue> {
    validate_refs(input.evidence_refs, "delivery dedup evidence ref")?;
    if let Some(result_ref) = input.semantic_result_ref {
        require_ref(result_ref, molten_preserves_shell::FieldLabel("delivery dedup semantic result ref"))?;
    }
    require_ref(input.first_receipt_ref, molten_preserves_shell::FieldLabel("delivery dedup first receipt ref"))?;
    Ok(record("dedup-entry-v1", vec![
        string(molten_preserves_shell::DELIVERY_DEDUP_ENTRY_SCHEMA),
        record("dedup-key", vec![string(input.dedup_key)]),
        record("operation", vec![string(&input.operation.operation_ref)]),
        record("scope", vec![string(&input.operation.scope_ref)]),
        record("producer", vec![string(&input.operation.producer)]),
        record("consumer", vec![string(&input.operation.consumer)]),
        record("sequence", vec![molten_preserves_shell::u64_value(input.operation.sequence)]),
        record("intent", vec![string(&input.operation.intent)]),
        record("payload", vec![string(&input.operation.payload_ref)]),
        record("semantic-result", vec![optional_ref_value(input.semantic_result_ref)]),
        record("first-receipt", vec![string(input.first_receipt_ref)]),
        record("evidence", vec![strings_sequence(input.evidence_refs)]),
        checks_value(&[
            ("first-receipt-bound", "pass"),
            ("payload-ref-bound", "pass"),
            ("retention-pinned", "pass"),
        ]),
    ]))
}

pub(super) struct DedupEntryValueInput<'a> {
    pub(super) dedup_key: &'a str,
    pub(super) operation: &'a OperationId,
    pub(super) semantic_result_ref: Option<&'a str>,
    pub(super) first_receipt_ref: &'a str,
    pub(super) evidence_refs: &'a [String],
}

pub(super) fn idempotency_receipt_value(input: IdempotencyReceiptValueInput<'_>) -> Result<IoValue> {
    validate_decision(input.decision)?;
    require_ref(input.operation_ref, molten_preserves_shell::FieldLabel("delivery idempotency operation ref"))?;
    require_ref(input.scope_ref, molten_preserves_shell::FieldLabel("delivery idempotency scope ref"))?;
    require_ref(input.window_ref, molten_preserves_shell::FieldLabel("delivery idempotency window ref"))?;
    if let Some(prior) = input.prior_receipt_ref {
        require_ref(prior, molten_preserves_shell::FieldLabel("delivery idempotency prior receipt ref"))?;
    }
    if let Some(result) = input.semantic_result_ref {
        require_ref(result, molten_preserves_shell::FieldLabel("delivery idempotency semantic result ref"))?;
    }
    validate_side_effect(input.side_effect)?;
    validate_diagnostics(input.diagnostics)?;
    Ok(record("delivery-idempotency-receipt-v1", vec![
        string(molten_preserves_shell::DELIVERY_IDEMPOTENCY_RECEIPT_SCHEMA),
        record("decision", vec![string(input.decision)]),
        record("operation", vec![string(input.operation_ref)]),
        record("scope", vec![string(input.scope_ref)]),
        record("window", vec![string(input.window_ref)]),
        record("prior", vec![optional_ref_value(input.prior_receipt_ref)]),
        record("semantic-result", vec![optional_ref_value(input.semantic_result_ref)]),
        record("side-effect", vec![string(input.side_effect)]),
        record("diagnostics", vec![strings_sequence(input.diagnostics)]),
        record("checks", vec![molten_preserves_shell::sequence(
            input
                .checks
                .iter()
                .map(|(name, status)| record("check", vec![string(name), string(status)]))
                .collect(),
        )]),
    ]))
}

pub(super) struct IdempotencyReceiptValueInput<'a> {
    pub(super) decision: &'a str,
    pub(super) operation_ref: &'a str,
    pub(super) scope_ref: &'a str,
    pub(super) window_ref: &'a str,
    pub(super) prior_receipt_ref: Option<&'a str>,
    pub(super) semantic_result_ref: Option<&'a str>,
    pub(super) side_effect: &'a str,
    pub(super) diagnostics: &'a [String],
    pub(super) checks: &'a [(&'a str, &'a str)],
}

pub(super) fn dedup_key_ref(operation: &OperationId) -> Result<String> {
    molten_preserves_shell::canonical_hash(&record("dedup-key-v1", vec![
        record("scope", vec![string(&operation.scope_ref)]),
        record("producer", vec![string(&operation.producer)]),
        record("consumer", vec![string(&operation.consumer)]),
        record("sequence", vec![molten_preserves_shell::u64_value(operation.sequence)]),
        record("intent", vec![string(&operation.intent)]),
    ]))
}

pub(super) fn validate_operation_input(input: &OperationIdInput) -> Result<()> {
    require_ref(&input.scope_ref, molten_preserves_shell::FieldLabel("delivery operation scope ref"))?;
    validate_name(&input.producer, molten_preserves_shell::FieldLabel("delivery operation producer"))?;
    validate_name(&input.consumer, molten_preserves_shell::FieldLabel("delivery operation consumer"))?;
    validate_name(&input.intent, molten_preserves_shell::FieldLabel("delivery operation intent"))?;
    require_ref(&input.payload_ref, molten_preserves_shell::FieldLabel("delivery operation payload ref"))?;
    validate_refs(&input.policy_refs, "delivery operation policy ref")?;
    ensure_count_at_most(input.policy_refs.len(), CountBound(MAX_REFS), "delivery operation policy refs")
}

pub(super) fn validate_scope_profile(profile: &str) -> Result<()> {
    let scopes = [
        SCOPE_ACTOR_TURN,
        SCOPE_SERVICE_LIFECYCLE,
        SCOPE_PROTOCOL_SESSION,
        SCOPE_REMOTE_TOPIC,
        SCOPE_JOB_WORKER,
        SCOPE_CONTROL_COMMAND,
    ];
    let label = molten_preserves_shell::FieldLabel("delivery scope profile");
    molten_preserves_shell::validate_vocabulary(profile, &scopes, label)
}

pub(super) fn validate_decision(decision: &str) -> Result<()> {
    let values = ["first", "duplicate", "conflict", "stale", "gap", "retry", "deny"];
    let label = molten_preserves_shell::FieldLabel("idempotency decision");
    molten_preserves_shell::validate_vocabulary(decision, &values, label)
}

pub(super) fn validate_side_effect(side_effect: &str) -> Result<()> {
    let label = molten_preserves_shell::FieldLabel("delivery side effect");
    molten_preserves_shell::validate_vocabulary(side_effect, &["commit", "suppress"], label)
}

pub(super) fn validate_diagnostics(diagnostics: &[String]) -> Result<()> {
    ensure_count_at_most(diagnostics.len(), CountBound(MAX_DIAGNOSTICS), "delivery diagnostics")?;
    diagnostics
        .iter()
        .try_for_each(|d| validate_name(d, molten_preserves_shell::FieldLabel("delivery diagnostic")))
}

pub(super) fn validate_name(value: &str, label: molten_preserves_shell::FieldLabel<'_>) -> Result<()> {
    if value.trim().is_empty() || value.contains('\0') || value.len() > MAX_SCOPE_NAME_LEN {
        return Err(Failure::invalid_harness(format!("invalid {} {value:?}", label.0)));
    }
    Ok(())
}

pub(super) fn validate_refs(refs: &[String], label: &str) -> Result<()> {
    ensure_count_at_most(refs.len(), CountBound(MAX_REFS), label)?;
    refs.iter()
        .try_for_each(|reference| require_ref(reference, molten_preserves_shell::FieldLabel(label)))
}

pub(super) fn require_ref(reference: &str, label: molten_preserves_shell::FieldLabel<'_>) -> Result<()> {
    let style = molten_preserves_shell::ContentRefErrorStyle::UnsupportedField;
    molten_preserves_shell::validate_content_ref_styled(reference, label, style)
}

pub(super) fn ensure_count_at_most(actual: usize, maximum: CountBound, label: &str) -> Result<()> {
    let bound = maximum.0;
    (actual <= bound)
        .then_some(())
        .ok_or_else(|| Failure::invalid_harness(format!("{label} count {actual} exceeds bound {bound}")))
}

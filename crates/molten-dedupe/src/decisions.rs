use super::*;

pub(super) struct FirstDecisionInput<'a> {
    pub(super) request: CheckRequest<'a>,
    pub(super) publication_metadata: Option<&'a IoValue>,
}

pub(super) fn first_decision(
    input: FirstDecisionInput<'_>,
    db: &redb::Database,
    operation: OperationId,
    window: Window,
    dedup_key: String,
) -> Result<Decision> {
    let FirstDecisionInput {
        request: input,
        publication_metadata,
    } = input;
    let next_sequence = operation
        .sequence
        .checked_add(1)
        .ok_or_else(|| Failure::invalid_harness("delivery sequence overflow"))?;
    let updated_window = parse_window(&window_value(WindowValueInput {
        scope_profile: input.scope_profile,
        scope_ref: input.scope_ref,
        next_sequence,
        lowest_retained: window.lowest_retained,
        retention_refs: input.policy_refs,
    })?)?;
    let receipt_value = idempotency_receipt_value(IdempotencyReceiptValueInput {
        decision: "first",
        operation_ref: &operation.operation_ref,
        scope_ref: &operation.scope_ref,
        window_ref: &updated_window.window_ref,
        prior_receipt_ref: None,
        semantic_result_ref: input.semantic_result_ref,
        side_effect: "commit",
        diagnostics: &[],
        checks: &[
            ("dedup-before-commit", "pass"),
            ("sequence-window-advanced", "pass"),
            ("retention-pinned", "pass"),
        ],
    })?;
    let receipt = parse_receipt(&receipt_value)?;
    let entry_value = dedup_entry_value(DedupEntryValueInput {
        dedup_key: &dedup_key,
        operation: &operation,
        semantic_result_ref: input.semantic_result_ref,
        first_receipt_ref: &receipt.receipt_ref,
        evidence_refs: input.evidence_refs,
    })?;
    let entry = parse_dedup_entry(&entry_value)?;
    store_first_decision(db, &updated_window, &entry, &receipt, publication_metadata)?;
    debug_assert_eq!(updated_window.next_sequence, next_sequence);
    debug_assert_eq!(receipt.decision, "first");
    Ok(Decision {
        operation,
        window: updated_window,
        receipt,
        entry: Some(entry),
        should_commit_side_effect: true,
        prior_semantic_result_ref: None,
    })
}

pub(super) fn duplicate_or_conflict_decision(
    db: &redb::Database,
    operation: OperationId,
    window: Window,
    entry: DedupEntry,
    law: &IdempotencyDecisionLaw,
) -> Result<Decision> {
    let decision = law.kind.as_str();
    let receipt_value = idempotency_receipt_value(IdempotencyReceiptValueInput {
        decision,
        operation_ref: &operation.operation_ref,
        scope_ref: &operation.scope_ref,
        window_ref: &window.window_ref,
        prior_receipt_ref: law.prior_receipt_ref.as_deref(),
        semantic_result_ref: law.prior_semantic_result_ref.as_deref(),
        side_effect: "suppress",
        diagnostics: &law.diagnostics,
        checks: &[
            ("dedup-before-commit", "pass"),
            (
                "duplicate-suppresses-side-effects",
                if matches!(law.kind, IdempotencyDecisionKind::Duplicate) {
                    "pass"
                } else {
                    "n/a"
                },
            ),
            (
                "conflict-denies-before-side-effects",
                if matches!(law.kind, IdempotencyDecisionKind::Conflict) {
                    "pass"
                } else {
                    "n/a"
                },
            ),
        ],
    })?;
    let receipt = parse_receipt(&receipt_value)?;
    store_receipt(db, &receipt)?;
    debug_assert!(!law.should_commit_side_effect);
    debug_assert_eq!(receipt.decision, decision);
    Ok(Decision {
        operation,
        window,
        receipt,
        entry: Some(entry),
        should_commit_side_effect: law.should_commit_side_effect,
        prior_semantic_result_ref: law.prior_semantic_result_ref.clone(),
    })
}

/// A repeat of one operation is a duplicate when every binding field matches,
/// and a conflict when any of them changed.
pub(super) fn prior_entry_law(
    entry: &DedupEntry,
    operation: &OperationId,
    evidence_refs: &[String],
) -> IdempotencyDecisionLaw {
    let has_same_operation = entry.operation_ref == operation.operation_ref;
    let has_same_payload = entry.payload_ref == operation.payload_ref;
    let has_same_evidence = entry.evidence_refs == evidence_refs;
    let law = if has_same_operation && has_same_payload && has_same_evidence {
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
    };
    debug_assert!(!law.should_commit_side_effect);
    debug_assert!(law.prior_receipt_ref.is_some());
    law
}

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
    debug_assert_eq!(receipt.decision, decision);
    debug_assert_eq!(receipt.side_effect, "suppress");
    Ok(Decision {
        operation,
        window,
        receipt,
        entry: None,
        should_commit_side_effect: false,
        prior_semantic_result_ref: None,
    })
}

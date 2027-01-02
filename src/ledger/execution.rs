use super::*;

pub(super) fn record_execution(
    input: ReviewInput<'_>,
    entry: &Entry,
    retention_class: &str,
    review: &mut Review,
) -> crate::failures::Result<bool> {
    if input.source.dry_run {
        return Ok(false);
    }
    let apply_ref = matching_apply_ref(ApplyRefMatchInput {
        root: input.root,
        apply_refs: input.source.apply_refs,
        subsystem: "ledger-gc",
        action: input.action,
        object_ref: &entry.artifact_ref,
        object_kind: &entry.artifact_kind,
        retention_class,
    });
    let execution_gate = crate::custody::store_gc_execution_gate(crate::custody::GcExecutionGateInput {
        root: input.root,
        subsystem: "ledger-gc",
        action: input.action,
        object_ref: &entry.artifact_ref,
        object_kind: &entry.artifact_kind,
        retention_class,
        apply_ref,
    })?;
    push_bounded(
        &mut review.execution_gate_refs,
        execution_gate.execution_ref.clone(),
        MAX_SCAN_ENTRIES,
        "ledger retention execution gate refs",
    )?;
    debug_assert!(!execution_gate.execution_ref.is_empty());
    debug_assert!(!review.execution_gate_refs.is_empty());
    if execution_gate.decision == "pass" {
        return Ok(false);
    }
    extend_refs(
        &mut review.execution_diagnostics,
        &execution_gate.diagnostics,
        "ledger retention execution diagnostics",
    )?;
    Ok(true)
}

pub(super) fn decision_for(denied_refs: &[String]) -> &'static str {
    if denied_refs.is_empty() { "pass" } else { "deny" }
}

pub(super) fn remove_entries(
    root: &std::path::Path,
    candidates: &[Entry],
    is_dry_run: bool,
    decision: &str,
) -> crate::failures::Result<Vec<String>> {
    let mut removed_refs = Vec::new();
    if decision == "pass" {
        for entry in candidates {
            push_bounded(&mut removed_refs, entry.artifact_ref.clone(), MAX_SCAN_ENTRIES, "ledger removed refs")?;
            if !is_dry_run {
                std::fs::remove_file(content_path(root, &entry.artifact_ref)?)
                    .map_err(crate::failures::Failure::from)?;
            }
        }
    }
    Ok(removed_refs)
}

pub(super) struct OutcomeInput<'a> {
    pub(super) is_dry_run: bool,
    pub(super) decision: &'a str,
    pub(super) removed_refs: &'a [String],
    pub(super) evidence_summary: preserves::IOValue,
    pub(super) review: &'a Review,
}

pub(super) fn outcome_value(input: OutcomeInput<'_>) -> preserves::IOValue {
    crate::codec::record("ledger-gc-receipt-v1", vec![
        crate::codec::string(crate::codec::EVIDENCE_LEDGER_GC_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("mode", vec![crate::codec::string(mode_for(input.is_dry_run))]),
        crate::codec::record("removed", vec![crate::codec::sequence(
            input.removed_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("retention", vec![crate::codec::sequence(
            input.review.retention_receipt_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("retention-execution", vec![crate::codec::sequence(
            input.review.execution_gate_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("denied", vec![crate::codec::sequence(
            input.review.denied_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("retention-evidence", vec![input.evidence_summary]),
        crate::codec::record("retention-admission", vec![crate::codec::sequence(
            input.review.admission_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("retention-diagnostics", vec![crate::codec::sequence(
            input.review.admission_diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("retention-execution-diagnostics", vec![crate::codec::sequence(
            input.review.execution_diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![outcome_checks(input.is_dry_run, input.decision, input.review)]),
    ])
}

fn mode_for(is_dry_run: bool) -> &'static str {
    if is_dry_run { "dry-run" } else { "apply" }
}

fn outcome_checks(is_dry_run: bool, decision: &str, review: &Review) -> preserves::IOValue {
    crate::codec::sequence(vec![
        crate::codec::record("check", vec![crate::codec::string("pin-preservation"), crate::codec::string("pass")]),
        crate::codec::record("check", vec![crate::codec::string("derived-index-scan"), crate::codec::string("pass")]),
        crate::codec::record("check", vec![
            crate::codec::string("retention-receipt-bound"),
            crate::codec::string("pass"),
        ]),
        crate::codec::record("check", vec![
            crate::codec::string("retention-execution-gate"),
            crate::codec::string(pass_or_fail(is_dry_run || review.execution_diagnostics.is_empty())),
        ]),
        crate::codec::record("check", vec![
            crate::codec::string("retention-authority-evidence"),
            crate::codec::string(pass_or_fail(review.admission_diagnostics.is_empty())),
        ]),
        crate::codec::record("check", vec![
            crate::codec::string("deny-before-removal"),
            crate::codec::string(if decision == "pass" { "pass" } else { "fail" }),
        ]),
    ])
}

fn pass_or_fail(value: bool) -> &'static str {
    if value { "pass" } else { "fail" }
}

struct ApplyRefMatchInput<'a> {
    root: &'a std::path::Path,
    apply_refs: &'a [String],
    subsystem: &'a str,
    action: &'a str,
    object_ref: &'a str,
    object_kind: &'a str,
    retention_class: &'a str,
}

fn matching_apply_ref<'a>(input: ApplyRefMatchInput<'a>) -> Option<&'a str> {
    debug_assert!(!input.subsystem.is_empty());
    debug_assert!(!input.object_ref.is_empty());
    let mut fallback_ref = None;
    for apply_ref in input.apply_refs {
        let Ok(apply) = crate::custody::read_gc_apply(input.root, apply_ref) else {
            if fallback_ref.is_none() {
                fallback_ref = Some(apply_ref.as_str());
            }
            continue;
        };
        let is_scope_match =
            apply.decision == "pass" && apply.subsystem == input.subsystem && apply.action == input.action;
        let is_object_match = apply.object_ref == input.object_ref
            && apply.object_kind == input.object_kind
            && apply.retention_class == input.retention_class;
        if is_scope_match && is_object_match {
            return Some(apply_ref.as_str());
        }
        if fallback_ref.is_none() {
            fallback_ref = Some(apply_ref.as_str());
        }
    }
    fallback_ref
}

pub(super) fn retention_class(artifact_kind: &str) -> &'static str {
    if artifact_kind.contains("secret") || artifact_kind.contains("encrypted") || artifact_kind.contains("redaction") {
        crate::custody::CLASS_PRIVATE_SECRET_REF
    } else if artifact_kind.contains("cache") {
        crate::custody::CLASS_EPHEMERAL_CACHE
    } else if artifact_kind.contains("artifact") || artifact_kind.contains("manifest") {
        crate::custody::CLASS_PUBLIC_ARTIFACT
    } else {
        crate::custody::CLASS_AUDIT_RECEIPT
    }
}

pub fn artifact_kind(value: &preserves::IOValue) -> &'static str {
    for table in ARTIFACT_KIND_TABLES {
        for &(record_label, kind) in *table {
            if value.collect_simple_record(record_label, None).is_some() {
                return kind;
            }
        }
    }
    "artifact"
}

pub(super) fn ensure_dirs_with_root(root: &CapabilityLedgerRoot) -> crate::failures::Result<()> {
    root.root().create_dir_all(&crate::local_store::Locator::parse("content")?)?;
    root.root().create_dir_all(&crate::local_store::Locator::parse("pins")?)
}

pub(super) fn content_store_path(artifact_ref: &str) -> crate::failures::Result<crate::local_store::Locator> {
    crate::local_store::Locator::parse("content")?.join(&filename_for_ref(artifact_ref)?)
}

pub(super) fn ensure_dirs(root: &std::path::Path) -> crate::failures::Result<()> {
    std::fs::create_dir_all(root.join("content")).map_err(crate::failures::Failure::from)?;
    std::fs::create_dir_all(root.join("pins")).map_err(crate::failures::Failure::from)
}

pub(super) fn content_path(root: &std::path::Path, artifact_ref: &str) -> crate::failures::Result<std::path::PathBuf> {
    Ok(root.join("content").join(filename_for_ref(artifact_ref)?))
}

pub(super) fn pin_path(root: &std::path::Path, artifact_ref: &str) -> crate::failures::Result<std::path::PathBuf> {
    Ok(root.join("pins").join(filename_for_ref(artifact_ref)?))
}

pub(super) fn push_bounded<T>(
    values: &mut impl crate::bounded::VecSink<T>,
    value: T,
    maximum: usize,
    label: &str,
) -> crate::failures::Result<()> {
    let total = values
        .item_count()
        .checked_add(1)
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("{label} count overflow")))?;
    if total > maximum {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "{label} count {total} exceeds bound {maximum}"
        )));
    }
    values.push_item(value);
    Ok(())
}

pub(super) fn filename_for_ref(artifact_ref: &str) -> crate::failures::Result<String> {
    let hex = crate::codec::content_ref_hex(artifact_ref).map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("unsupported ledger artifact ref {artifact_ref}: {error}"))
    })?;
    Ok(format!("blake3_{hex}.bin"))
}

// r[impl molten.runtime_spine.canonical_content_refs.filename_readback]
pub(super) fn ref_from_filename(filename: &str) -> Option<String> {
    let hex = filename.strip_prefix("blake3_").and_then(|value| value.strip_suffix(".bin"))?;
    crate::codec::content_ref_from_hex(hex).ok()
}

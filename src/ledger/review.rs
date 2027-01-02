use super::*;

pub(super) fn review_entries(input: ReviewInput<'_>, candidates: &[Entry]) -> crate::failures::Result<Review> {
    let mut review = Review::default();
    for entry in candidates {
        let retention_class = retention_class(&entry.artifact_kind);
        let admission = crate::custody::admit_destructive_evidence(crate::custody::DestructiveAdmissionInput {
            root: input.root,
            evidence: input.source.retention_evidence,
            object_ref: &entry.artifact_ref,
            object_kind: &entry.artifact_kind,
            retention_class,
            action: input.action,
        })?;
        extend_refs(
            &mut review.admission_diagnostics,
            &admission.diagnostics,
            "ledger retention admission diagnostics",
        )?;
        extend_refs(&mut review.admission_refs, &admission.admitted_refs, "ledger retention admission refs")?;
        let evaluation = crate::custody::evaluate(crate::custody::EvaluationInput {
            root: input.root,
            object_ref: &entry.artifact_ref,
            object_kind: &entry.artifact_kind,
            retention_class,
            action: input.action,
            requester_ref: input.requester_ref,
            is_reference_index_complete: input.source.retention_evidence.is_reference_index_complete,
            retained_refs: &input.source.retention_evidence.retained_refs,
            remote_refs: &input.source.retention_evidence.remote_refs,
            policy_refs: &input.source.retention_evidence.policy_refs,
            evidence_refs: &input.source.retention_evidence.evidence_refs,
            has_delete_authority: admission.has_delete_authority,
            has_remote_gc_clearance: admission.has_remote_gc_clearance,
        })?;
        push_bounded(
            &mut review.retention_receipt_refs,
            evaluation.receipt.receipt_ref.clone(),
            MAX_SCAN_ENTRIES,
            "ledger retention receipt refs",
        )?;
        let is_execution_denied = record_execution(input, entry, retention_class, &mut review)?;
        if admission.decision != "pass" || evaluation.receipt.decision != "pass" || is_execution_denied {
            push_bounded(
                &mut review.denied_refs,
                entry.artifact_ref.clone(),
                MAX_SCAN_ENTRIES,
                "ledger retention denials",
            )?;
        }
    }
    debug_assert_eq!(review.retention_receipt_refs.len(), candidates.len());
    debug_assert!(review.denied_refs.len() <= candidates.len());
    Ok(review)
}

pub(super) fn extend_refs(
    target: &mut impl crate::bounded::VecSink<String>,
    values: &[String],
    label: &str,
) -> crate::failures::Result<()> {
    for value in values {
        push_bounded(target, value.clone(), MAX_SCAN_ENTRIES, label)?;
    }
    Ok(())
}

pub(super) fn pinned_refs(root: &std::path::Path) -> crate::failures::Result<Vec<String>> {
    let pins = root.join("pins");
    if !pins.exists() {
        return Ok(Vec::new());
    }
    let mut refs = Vec::new();
    for entry in std::fs::read_dir(pins).map_err(crate::failures::Failure::from)? {
        let entry = entry.map_err(crate::failures::Failure::from)?;
        if entry.file_type().map_err(crate::failures::Failure::from)?.is_file() {
            let reference = std::fs::read_to_string(entry.path()).map_err(crate::failures::Failure::from)?;
            crate::codec::validate_content_ref(&reference).map_err(|error| {
                crate::failures::Failure::invalid_harness(format!(
                    "ledger pin file contains invalid content ref {reference}: {error}"
                ))
            })?;
            push_bounded(&mut refs, reference, MAX_SCAN_ENTRIES, "ledger pinned refs")?;
        }
    }
    debug_assert!(refs.len() <= MAX_SCAN_ENTRIES);
    debug_assert!(refs.iter().all(|reference| !reference.is_empty()));
    Ok(refs)
}

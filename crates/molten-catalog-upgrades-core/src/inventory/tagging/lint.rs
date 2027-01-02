//! Octet structured findings, fingerprint evidence, warning baselines, baseline receipts, review
//! manifests, gate policies and receipts, and source-gate requirement and validation labels.

use molten_preserves_core::model::*;

use crate::inventory::fields::*;
use crate::inventory::tagging::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const OCTET_BOUND: &str = "catalog octet classifications";

/// The fields of the `<counts ...>` record of arity `arity` at `fields[index]`.
fn counts(fields: &[PackedValue], index: usize, arity: u64) -> crate::failure::Result<&[PackedValue]> {
    simple_record(&fields[index], "counts", arity)
}

/// Octet structured findings and fingerprint evidence.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn octet_evidence_labels(value: &PackedValue) -> Labels {
    if let Some(fields) = value.symbol_record_fields("octet-structured-findings-v1", 7) {
        let count_fields = counts(fields, 4, 4)?;
        debug_assert_eq!(count_fields.len(), 4);
        return Ok(Some(vec![
            "octet-structured-findings:summary-index".to_string(),
            format!("octet-findings-total:{}", record_u64(&count_fields[0], "total")?),
            format!("octet-findings-parsed:{}", record_u64(&count_fields[1], "parsed")?),
            format!("octet-findings-unkeyed:{}", record_u64(&count_fields[2], "unkeyed")?),
            format!("octet-findings-critical:{}", record_u64(&count_fields[3], "critical")?),
        ]));
    }
    // Eight fields since the fingerprint binds the gated source closure; archived evidence has seven.
    let fingerprint = value
        .symbol_record_fields("octet-fingerprint-evidence-v1", 8)
        .or_else(|| value.symbol_record_fields("octet-fingerprint-evidence-v1", 7));
    let Some(fields) = fingerprint else {
        return Ok(None);
    };
    debug_assert!(fields.len() == 7 || fields.len() == 8);
    let source_paths = record_sequence_len(&fields[3], "source-paths")?;
    let object_count = record_u64(&fields[4], "object-count")?;
    let pure_cache_blocked = record_u64(&fields[5], "pure-cache-blocked")?;
    Ok(Some(vec![
        "octet-fingerprint-evidence:object-corpus".to_string(),
        format!("octet-fingerprint-source-paths:{source_paths}"),
        format!("octet-fingerprint-object-count:{object_count}"),
        format!("octet-fingerprint-pure-cache-blocked:{pure_cache_blocked}"),
    ]))
}

/// Octet warning baselines, baseline receipts, and review manifests.
pub fn octet_baseline_labels(value: &PackedValue) -> Labels {
    if let Some(fields) = value.symbol_record_fields("octet-warning-baseline-v1", 14) {
        debug_assert_eq!(fields.len(), 14);
        return warning_baseline_labels(fields).map(Some);
    }
    if let Some(fields) = value.symbol_record_fields("octet-baseline-receipt-v1", 12) {
        debug_assert_eq!(fields.len(), 12);
        return baseline_receipt_labels(fields).map(Some);
    }
    let Some(fields) = value.symbol_record_fields("octet-review-manifest-v1", 6) else {
        return Ok(None);
    };
    let profile = record_string(&fields[1], "profile")?;
    let expires_at = record_string(&fields[2], "expires-at")?;
    let finding_count = record_sequence_len(&fields[3], "finding-keys")?;
    Ok(Some(vec![
        "octet-review-manifest:critical-finding-review".to_string(),
        format!("octet-review-profile:{profile}"),
        format!("octet-review-expires-at:{expires_at}"),
        format!("octet-review-finding-count:{finding_count}"),
    ]))
}

fn warning_baseline_labels(fields: &[PackedValue]) -> crate::failure::Result<Vec<String>> {
    debug_assert_eq!(fields.len(), 14);
    let expires_at = record_string(&fields[3], "expires-at")?;
    let finding_count = record_sequence_len(&fields[8], "finding-keys")?;
    let critical_count = record_sequence_len(&fields[9], "critical-finding-keys")?;
    let review_refs = record_string_sequence(&fields[12], "review-refs")?;
    let burn_down = simple_record(&fields[11], "burn-down", 3)?;
    debug_assert_eq!(burn_down.len(), 3);
    let total = record_u64(&burn_down[0], "total")?;
    let target_next = record_u64(&burn_down[1], "target-next")?;
    let deadline = record_string(&burn_down[2], "deadline")?;
    let labels = vec![
        "octet-baseline:warning-quarantine".to_string(),
        format!("octet-baseline-findings:{finding_count}"),
        format!("octet-baseline-critical:{critical_count}"),
        format!("octet-baseline-expires-at:{expires_at}"),
        format!("octet-baseline-burn-down-total:{total}"),
        format!("octet-baseline-burn-down-target-next:{target_next}"),
        format!("octet-baseline-burn-down-deadline:{deadline}"),
    ];
    with_each(labels, molten_preserves_core::view::FieldLabel("octet-review-ref"), &review_refs, OCTET_BOUND)
}

fn baseline_receipt_labels(fields: &[PackedValue]) -> crate::failure::Result<Vec<String>> {
    let decision = record_string(&fields[1], "decision")?;
    let new_count = record_sequence_len(&fields[4], "new-findings")?;
    let removed_count = record_sequence_len(&fields[5], "removed-findings")?;
    let unchanged_count = record_sequence_len(&fields[6], "unchanged-findings")?;
    let critical_unreviewed = record_sequence_len(&fields[7], "critical-unreviewed")?;
    let review_refs = record_string_sequence(&fields[8], "review-refs")?;
    let labels = vec![
        "octet-baseline-receipt:quarantine-check".to_string(),
        format!("octet-baseline-decision:{decision}"),
        format!("octet-baseline-new-findings:{new_count}"),
        format!("octet-baseline-removed-findings:{removed_count}"),
        format!("octet-baseline-unchanged-findings:{unchanged_count}"),
        format!("octet-baseline-critical-unreviewed:{critical_unreviewed}"),
    ];
    with_each(labels, molten_preserves_core::view::FieldLabel("octet-review-ref"), &review_refs, OCTET_BOUND)
}

/// Octet gate policies and receipts, and source-gate requirements and validations.
pub fn octet_gate_labels(value: &PackedValue) -> Labels {
    if let Some(fields) = value.symbol_record_fields("octet-gate-policy-v1", 8) {
        let profile = record_string(&fields[1], "profile")?;
        let required_artifacts = record_sequence_len(&fields[3], "required-artifacts")?;
        let critical_lints = record_sequence_len(&fields[5], "critical-lints")?;
        return Ok(Some(vec![
            "octet-gate-policy:strict-source-gate".to_string(),
            format!("octet-gate-profile:{profile}"),
            format!("octet-gate-required-artifacts:{required_artifacts}"),
            format!("octet-gate-critical-lints:{critical_lints}"),
        ]));
    }
    if let Some(fields) = value.symbol_record_fields("octet-gate-receipt-v1", 15) {
        return gate_receipt_labels(fields).map(Some);
    }
    source_gate_labels(value)
}

fn gate_receipt_labels(fields: &[PackedValue]) -> crate::failure::Result<Vec<String>> {
    let decision = record_string(&fields[1], "decision")?;
    let count_fields = counts(fields, 12, 6)?;
    Ok(vec![
        "octet-gate-receipt:strict-source-gate".to_string(),
        format!("octet-gate-decision:{decision}"),
        format!("octet-gate-findings:{}", record_u64(&count_fields[0], "findings")?),
        format!("octet-gate-warnings:{}", record_u64(&count_fields[1], "warnings")?),
        format!("octet-gate-errors:{}", record_u64(&count_fields[2], "errors")?),
        format!("octet-gate-critical:{}", record_u64(&count_fields[4], "critical")?),
    ])
}

fn source_gate_labels(value: &PackedValue) -> Labels {
    if let Some(fields) = value.symbol_record_fields("octet-source-gate-requirement-v1", 10) {
        debug_assert_eq!(fields.len(), 10);
        let consumer = record_string(&fields[1], "consumer")?;
        let source_scope = record_sequence_len(&fields[4], "source-scope")?;
        return Ok(Some(vec![
            "octet-source-gate-requirement:downstream-consumer".to_string(),
            format!("octet-source-gate-consumer:{consumer}"),
            format!("octet-source-gate-scope-paths:{source_scope}"),
        ]));
    }
    let Some(fields) = value.symbol_record_fields("octet-source-gate-validation-v1", 13) else {
        return Ok(None);
    };
    let decision = record_string(&fields[1], "decision")?;
    let count_fields = counts(fields, 10, 6)?;
    debug_assert_eq!(count_fields.len(), 6);
    let findings = record_u64(&count_fields[0], "findings")?;
    let critical = record_u64(&count_fields[4], "critical")?;
    Ok(Some(vec![
        "octet-source-gate-validation:strict-receipt-content".to_string(),
        format!("octet-source-gate-decision:{decision}"),
        format!("octet-source-gate-findings:{findings}"),
        format!("octet-source-gate-critical:{critical}"),
    ]))
}

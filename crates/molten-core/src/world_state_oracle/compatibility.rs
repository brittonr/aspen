use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod rows;

pub use rows::standard_compatibility_rows;

pub const STANDARD_COMPATIBILITY_LIMITS: InteropLimits = InteropLimits {
    max_adapted: 2,
    max_intentional: 7,
    max_unsupported: 1,
    max_engine_gap: 0,
};

// r[impl molten.world_state_oracle.compatibility]
pub fn validate_compatibility_rows(
    rows: &[InteropRow],
    limits: InteropLimits,
) -> Result<InteropSummary, Vec<ExternalError>> {
    let mut issues = Vec::with_capacity(MAX_ORACLE_DIAGNOSTICS);
    let mut ids = alloc::collections::BTreeSet::new();
    let mut summary = InteropSummary {
        compatible: 0,
        adapted: 0,
        intentional: 0,
        unsupported: 0,
        engine_gap: 0,
    };
    let mut prior = None;
    for row in rows {
        let is_duplicate = !ids.insert(row.id.as_str());
        issues.extend(validate_row(row, prior, is_duplicate));
        prior = Some(row.id.as_str());
        summary = increment_status(summary, row.status);
    }
    issues.extend(validate_limits(&summary, limits));
    issues.sort();
    issues.dedup();
    debug_assert!(ids.len() <= rows.len());
    debug_assert!(issues.windows(2).all(|pair| pair[0] < pair[1]));
    if issues.is_empty() { Ok(summary) } else { Err(issues) }
}

fn validate_row(row: &InteropRow, prior: Option<&str>, is_duplicate: bool) -> Vec<ExternalError> {
    let mut issues = Vec::new();
    if is_duplicate {
        issues.push(ExternalError::DuplicateCompatibilityRow(row.id.clone()));
    }
    if prior.is_some_and(|prior_id| prior_id >= row.id.as_str()) {
        issues.push(ExternalError::NonCanonicalRowOrder);
    }
    if !is_blake3_ref(&row.evidence_ref) {
        issues.push(ExternalError::CompatibilityEvidenceMissing(row.id.clone()));
    }
    if row.fixture.is_empty() {
        issues.push(ExternalError::CompatibilityFixtureMissing(row.id.clone()));
    }
    if row.explanation.is_empty() {
        issues.push(ExternalError::CompatibilityExplanationMissing(row.id.clone()));
    }
    if row.status.requires_issue() && row.issue.as_deref().is_none_or(str::is_empty) {
        issues.push(ExternalError::CompatibilityIssueMissing(row.id.clone()));
    }
    debug_assert!(!issues.is_empty() || !is_duplicate);
    debug_assert!(!issues.is_empty() || (!row.fixture.is_empty() && !row.explanation.is_empty()));
    issues
}

fn validate_limits(summary: &InteropSummary, limits: InteropLimits) -> Vec<ExternalError> {
    let mut issues = Vec::with_capacity(4);
    for (status, actual, maximum) in [
        (InteropStatus::Adapted, summary.adapted, limits.max_adapted),
        (InteropStatus::Intentional, summary.intentional, limits.max_intentional),
        (InteropStatus::Unsupported, summary.unsupported, limits.max_unsupported),
        (InteropStatus::EngineGap, summary.engine_gap, limits.max_engine_gap),
    ] {
        if actual > maximum {
            issues.push(ExternalError::CompatibilityLimitExceeded(status));
        }
    }
    issues
}

fn increment_status(mut summary: InteropSummary, status: InteropStatus) -> InteropSummary {
    match status {
        InteropStatus::Compatible => summary.compatible = summary.compatible.saturating_add(1),
        InteropStatus::Adapted => summary.adapted = summary.adapted.saturating_add(1),
        InteropStatus::Intentional => summary.intentional = summary.intentional.saturating_add(1),
        InteropStatus::Unsupported => summary.unsupported = summary.unsupported.saturating_add(1),
        InteropStatus::EngineGap => summary.engine_gap = summary.engine_gap.saturating_add(1),
    }
    summary
}

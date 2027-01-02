use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub fn finalize_perf_voucher(
    plan: &PerfPlan,
    consumer_id: String,
    results: Vec<PerfOutcome>,
    unsupported_rows: Vec<PerfUnsupportedRow>,
) -> Result<PerfReceipt, Vec<PerfIssue>> {
    let expected_results = plan
        .operations
        .len()
        .checked_mul(usize::try_from(plan.repetitions).map_err(|_| vec![PerfIssue::ResultLimitExceeded])?)
        .ok_or_else(|| vec![PerfIssue::ResultLimitExceeded])?;
    if results.len() != expected_results || results.len() > MAX_WORLD_BENCHMARK_RESULTS {
        return Err(vec![PerfIssue::ResultLimitExceeded]);
    }
    let mut issues = results.iter().flat_map(|result| validate_perf_outcome(plan, result)).collect::<Vec<_>>();
    issues.extend(validate_complete_result_matrix(plan, &results));
    if !issues.is_empty() {
        return Err(super::sorted_issues(issues));
    }
    let threshold_results = evaluate_thresholds(&plan.thresholds, &results);
    let is_accepted = unsupported_rows.is_empty();
    let mut receipt = PerfReceipt {
        schema: WORLD_BENCHMARK_RECEIPT_SCHEMA.to_string(),
        receipt_ref: String::new(),
        plan_ref: plan.plan_ref.clone(),
        consumer_id,
        profile_ref: plan.profile_ref.clone(),
        source_revision: plan.source_revision.clone(),
        dataset_ref: plan.dataset_ref.clone(),
        preparation: plan.preparation,
        class: plan.class,
        adapters: plan.adapters.clone(),
        hardware_cohort: plan.hardware_cohort.clone(),
        bounds: plan.bounds.clone(),
        results,
        threshold_results,
        unsupported_rows,
        accepted: is_accepted,
        non_claims: perf_non_claims(),
    };
    receipt.receipt_ref = identify_perf_receipt(&receipt).map_err(|issue| vec![issue])?;
    debug_assert_eq!(receipt.results.len(), expected_results);
    debug_assert!(receipt.receipt_ref.starts_with("blake3:"));
    Ok(receipt)
}

pub fn validate_perf_voucher(receipt: &PerfReceipt, current_source_revision: &str) -> Vec<PerfIssue> {
    let mut issues = Vec::new();
    if receipt.schema != WORLD_BENCHMARK_RECEIPT_SCHEMA {
        issues.push(PerfIssue::SchemaMismatch);
    }
    let has_invalid_ref = [
        receipt.receipt_ref.as_str(),
        receipt.plan_ref.as_str(),
        receipt.profile_ref.as_str(),
        receipt.dataset_ref.as_str(),
    ]
    .iter()
    .any(|reference| !super::valid_reference(reference));
    if has_invalid_ref {
        issues.push(PerfIssue::InvalidReference("receipt_binding"));
    }
    if !super::valid_revision(&receipt.source_revision) {
        issues.push(PerfIssue::InvalidRevision);
    } else if receipt.source_revision != current_source_revision {
        issues.push(PerfIssue::StaleRevision);
    }
    if receipt.preparation == PerfPreparation::Unknown {
        issues.push(PerfIssue::UnknownPreparation);
    }
    if receipt.non_claims != perf_non_claims() {
        issues.push(PerfIssue::ReceiptOverclaim);
    }
    if receipt.accepted && !receipt.unsupported_rows.is_empty() {
        issues.push(PerfIssue::UnsupportedRowsPresent);
    }
    match identify_perf_receipt(receipt) {
        Ok(reference) if reference != receipt.receipt_ref => issues.push(PerfIssue::ReceiptIdentityMismatch),
        Err(issue) => issues.push(issue),
        Ok(_) => {}
    }
    debug_assert!(!has_invalid_ref || !issues.is_empty());
    debug_assert!(receipt.schema == WORLD_BENCHMARK_RECEIPT_SCHEMA || !issues.is_empty());
    super::sorted_issues(issues)
}

pub fn compare_perf_receipts(left: &PerfReceipt, right: &PerfReceipt) -> PerfComparison {
    let mut diagnostics = Vec::new();
    if left.class != right.class {
        diagnostics.push("benchmark-class-mismatch".to_string());
    }
    let is_cohort_mismatch = [
        left.profile_ref != right.profile_ref,
        left.dataset_ref != right.dataset_ref,
        left.source_revision != right.source_revision,
        left.preparation != right.preparation,
        left.hardware_cohort != right.hardware_cohort,
        left.adapters != right.adapters,
    ]
    .contains(&true);
    if is_cohort_mismatch {
        diagnostics.push("benchmark-cohort-mismatch".to_string());
    }
    debug_assert!(!is_cohort_mismatch || !diagnostics.is_empty());
    debug_assert_eq!(diagnostics.is_empty(), left.class == right.class && !is_cohort_mismatch);
    PerfComparison {
        schema: WORLD_BENCHMARK_COMPARISON_SCHEMA.to_string(),
        left_receipt_ref: left.receipt_ref.clone(),
        right_receipt_ref: right.receipt_ref.clone(),
        comparable: diagnostics.is_empty(),
        diagnostics,
        non_claims: perf_non_claims(),
    }
}

fn evaluate_thresholds(thresholds: &[PerfThreshold], results: &[PerfOutcome]) -> Vec<PerfThresholdOutcome> {
    thresholds
        .iter()
        .map(|threshold| {
            let observed_maximum = results
                .iter()
                .filter(|result| threshold.operation.is_none_or(|operation| result.operation == operation))
                .filter_map(|result| result.metric(threshold.metric))
                .max()
                .unwrap_or_default();
            PerfThresholdOutcome {
                name: threshold.name.clone(),
                metric: threshold.metric,
                observed_maximum,
                admitted_maximum: threshold.maximum,
                passed: observed_maximum <= threshold.maximum,
            }
        })
        .collect()
}

fn validate_complete_result_matrix(plan: &PerfPlan, results: &[PerfOutcome]) -> Vec<PerfIssue> {
    let mut issues = Vec::with_capacity(MAX_WORLD_BENCHMARK_RESULTS);
    for repetition in 0..plan.repetitions {
        for operation in &plan.operations {
            let count = results
                .iter()
                .filter(|result| result.repetition == repetition && result.operation == *operation)
                .count();
            if count != 1 {
                issues.push(PerfIssue::ResultLimitExceeded);
            }
        }
    }
    issues
}

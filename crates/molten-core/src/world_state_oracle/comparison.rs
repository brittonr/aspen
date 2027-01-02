use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.world_state_oracle.observations]
pub fn compare_external_observations(
    expected: &ExternalSighting,
    observed: &ExternalSighting,
) -> Result<ExternalComparison, Vec<ExternalError>> {
    let mut issues = validate_observation(expected, ExternalBounds::standard(), RefCheck::Required);
    issues.extend(validate_observation(observed, ExternalBounds::standard(), RefCheck::Required));
    if expected.case != observed.case {
        issues.push(ExternalError::ComparisonCaseMismatch);
    }
    issues.sort();
    issues.dedup();
    if !issues.is_empty() {
        return Err(issues);
    }

    let is_unsupported = matches!(expected.outcome, ExternalOutcome::Unsupported)
        || matches!(observed.outcome, ExternalOutcome::Unsupported);
    let first_divergence = if expected.branch != observed.branch {
        Some("branch".to_string())
    } else if expected.rows != observed.rows {
        first_row_divergence(&expected.rows, &observed.rows)
    } else if expected.outcome != observed.outcome {
        Some("outcome".to_string())
    } else {
        None
    };
    let decision = if is_unsupported {
        ComparisonDecision::Unsupported
    } else if first_divergence.is_some() {
        ComparisonDecision::Divergence
    } else {
        ComparisonDecision::Agreement
    };
    let mut comparison = ExternalComparison {
        schema: ORACLE_COMPARISON_SCHEMA.to_string(),
        comparison_ref: String::new(),
        expected_ref: expected.observation_ref.clone(),
        observed_ref: observed.observation_ref.clone(),
        decision,
        first_divergence,
        backend_roots_compared_as_global: false,
        non_claims: REQUIRED_ORACLE_NON_CLAIMS.to_vec(),
    };
    comparison.comparison_ref = identify_comparison(&comparison);
    debug_assert!(is_blake3_ref(&comparison.comparison_ref));
    debug_assert!(!comparison.backend_roots_compared_as_global);
    Ok(comparison)
}

pub fn validate_external_parity(comparison: &ExternalComparison) -> Vec<ExternalError> {
    let mut issues = Vec::with_capacity(5);
    if comparison.schema != ORACLE_COMPARISON_SCHEMA {
        issues.push(ExternalError::SchemaMismatch);
    }
    for reference in [&comparison.expected_ref, &comparison.observed_ref] {
        if !is_blake3_ref(reference) {
            issues.push(ExternalError::MalformedReference(reference.clone()));
        }
    }
    if comparison.backend_roots_compared_as_global || comparison.non_claims != REQUIRED_ORACLE_NON_CLAIMS {
        issues.push(ExternalError::ComparisonOverclaim);
    }
    if comparison.comparison_ref != identify_comparison(comparison) {
        issues.push(ExternalError::ComparisonIdentityMismatch);
    }
    issues.sort();
    issues.dedup();
    debug_assert!(issues.windows(2).all(|pair| pair[0] < pair[1]));
    debug_assert!(!issues.is_empty() || !comparison.backend_roots_compared_as_global);
    issues
}

pub(crate) fn first_row_divergence(expected: &[SemanticLedgerRow], observed: &[SemanticLedgerRow]) -> Option<String> {
    let common = expected.len().min(observed.len());
    for index in 0..common {
        if expected[index] != observed[index] {
            return Some(format!("rows[{index}]"));
        }
    }
    Some("row-count".to_string())
}

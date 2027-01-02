use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub fn validate_chaos_voucher(receipt: &ChaosConformanceReceipt, profile: &ChaosSpec) -> Vec<ChaosError> {
    let mut issues = Vec::with_capacity(profile.limits.max_unsupported_rows);
    if receipt.schema != WORLD_FAULT_RECEIPT_SCHEMA {
        issues.push(ChaosError::SchemaMismatch("world-fault-receipt"));
    }
    if receipt.source_revision != profile.source_revision || receipt.inventory_ref != profile.inventory_ref {
        issues.push(ChaosError::MalformedReference {
            field: "receipt-profile-binding",
            value: receipt.profile_ref.clone(),
        });
    }
    if identify_chaos_profile(profile).ok().as_ref() != Some(&receipt.profile_ref) {
        issues.push(ChaosError::MalformedReference {
            field: "receipt-profile-ref",
            value: receipt.profile_ref.clone(),
        });
    }
    validate_subscriber_result(receipt, profile, &mut issues);
    if receipt.mutation_authorized_by_evidence || receipt.cleanup_authorized_by_evidence {
        issues.push(ChaosError::EvidenceAuthorityOverclaim);
    }
    for non_claim in REQUIRED_WORLD_FAULT_NON_CLAIMS {
        if !receipt.non_claims.contains(&non_claim) {
            issues.push(ChaosError::ReceiptNonClaimMissing(non_claim));
        }
    }
    let unsupported_cases = receipt
        .unsupported_rows
        .iter()
        .map(|row| row.case_id.as_str())
        .collect::<alloc::collections::BTreeSet<_>>();
    for case in profile.cases.iter().filter(|case| case.mutation == ChaosTamperKind::Witness) {
        if !unsupported_cases.contains(case.case_id.as_str()) {
            issues.push(ChaosError::UnsupportedRowDropped(case.case_id.clone()));
        }
    }
    if !unsupported_cases.contains(super::PHYSICAL_FAILURE_PROFILE_CASE) {
        issues.push(ChaosError::UnsupportedRowDropped(super::PHYSICAL_FAILURE_PROFILE_CASE.to_string()));
    }
    issues.sort();
    issues.dedup();
    debug_assert!(issues.windows(2).all(|pair| pair[0] < pair[1]));
    debug_assert!(
        !issues.is_empty() || (!receipt.mutation_authorized_by_evidence && !receipt.cleanup_authorized_by_evidence)
    );
    issues
}

fn validate_subscriber_result(receipt: &ChaosConformanceReceipt, profile: &ChaosSpec, issues: &mut Vec<ChaosError>) {
    let initial_len = issues.len();
    let diagnostics =
        super::super::subscriber::listener_diagnostics(&profile.subscriber, receipt.subscriber.observation.as_ref());
    let expected = if diagnostics.is_empty() {
        ConformanceDisposition::Passed
    } else {
        ConformanceDisposition::Failed
    };
    if receipt.subscriber.disposition != expected {
        issues.push(ChaosError::SubscriberObservationMismatch("result-disposition"));
    }
    if receipt.subscriber.diagnostics != diagnostics {
        issues.push(ChaosError::SubscriberObservationMismatch("result-diagnostics"));
    }
    let is_failed = expected == ConformanceDisposition::Failed
        || receipt.results.iter().any(|result| result.disposition == ConformanceDisposition::Failed)
        || receipt.schedules.iter().any(|result| result.disposition == ConformanceDisposition::Failed);
    let aggregate = if is_failed {
        ConformanceDisposition::Failed
    } else {
        ConformanceDisposition::Passed
    };
    if receipt.decision != aggregate {
        issues.push(ChaosError::SubscriberObservationMismatch("aggregate-disposition"));
    }
    debug_assert!(issues.len() >= initial_len);
    debug_assert!(
        issues.len() > initial_len || (receipt.subscriber.disposition == expected && receipt.decision == aggregate)
    );
}

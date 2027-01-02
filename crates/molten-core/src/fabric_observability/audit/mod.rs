//! Read-only integrity plan evaluation. Findings never grant mutation authority.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod grading;
mod intake;

pub use intake::*;

use super::*;

// r[impl molten.fabric_observability.integrity_readonly]
pub fn evaluate_integrity_plan(
    profile: &ObservationProfile,
    plan: &IntegrityPlan,
    observations: &[ScanObservation],
    completion: &ScanCompletion,
) -> IntegrityResult {
    let mut issues = validate_observation_profile(profile);
    intake::validate_integrity_plan(profile, plan, &mut issues);
    intake::validate_completion(plan, observations, completion, &mut issues);
    let target_index = plan
        .targets
        .iter()
        .map(|target| (target.item_ref.clone(), target))
        .collect::<alloc::collections::BTreeMap<_, _>>();
    let observation_index = intake::index_observations(profile, plan, observations, &mut issues);
    let mut ledger = grading::FindingLedger::new(plan, issues);
    for target in &plan.targets {
        match observation_index.get(&target.item_ref) {
            Some(observation) => ledger.classify(target, observation),
            None => ledger.push_missing(target),
        }
    }
    for observation in observations {
        if !target_index.contains_key(&observation.item_ref) {
            ledger.push_unexpected(observation);
        }
    }
    ledger.add_completion(completion);
    let is_complete = completion.exhausted
        && !completion.cancelled
        && !completion.unavailable
        && completion.scanned_items == observations.len()
        && completion.scanned_items == completion.declared_items
        && completion.declared_items == plan.targets.len()
        && plan.targets.iter().all(|target| observation_index.contains_key(&target.item_ref));
    let (findings, issues) = ledger.into_parts();
    let decision = grading::integrity_decision(plan, completion, &findings, &issues, is_complete);
    debug_assert!(findings.len() <= plan.max_findings);
    debug_assert!(!is_complete || completion.scanned_items == plan.targets.len());
    IntegrityResult {
        plan_ref: plan.plan_ref.clone(),
        decision,
        scanned_items: completion.scanned_items,
        declared_items: completion.declared_items,
        findings,
        complete: is_complete,
        mutation_performed: false,
        issues,
    }
}

// r[impl molten.fabric_observability.integrity_readonly]
pub fn admit_integrity_mutation(
    finding_ref: &str,
    authority: Option<&IntegrityMutationAuthority>,
) -> AuthorityDecision {
    let Some(authority) = authority else {
        return AuthorityDecision::Deny;
    };
    let has_valid_authority = authority.schema == INTEGRITY_MUTATION_AUTHORITY_SCHEMA
        && crate::fabric::valid_blake3_ref(&authority.authority_ref)
        && crate::fabric::valid_blake3_ref(&authority.policy_ref);
    let has_valid_findings = crate::fabric::valid_blake3_ref(finding_ref)
        && authority.finding_refs.iter().any(|candidate| candidate == finding_ref)
        && authority.finding_refs.iter().all(|candidate| crate::fabric::valid_blake3_ref(candidate));
    if !has_valid_authority || !has_valid_findings {
        return AuthorityDecision::Deny;
    }
    AuthorityDecision::Admit
}

pub fn validate_integrity_result(profile: &ObservationProfile, result: &IntegrityResult) -> Vec<ObservabilityIssue> {
    let mut issues = validate_observation_profile(profile);
    if !crate::fabric::valid_blake3_ref(&result.plan_ref) {
        issues.push(ObservabilityIssue::MalformedRef("integrity-result-plan-ref"));
    }
    if result.findings.len() > profile.bounds.max_findings {
        issues.push(ObservabilityIssue::FindingLimitExceeded);
    }
    if result.mutation_performed {
        issues.push(ObservabilityIssue::MutationWithoutAuthority);
    }
    if result.complete && result.scanned_items != result.declared_items {
        issues.push(ObservabilityIssue::PartialScan);
    }
    if result.decision == IntegrityDecision::Pass && (!result.complete || !result.findings.is_empty()) {
        issues.push(ObservabilityIssue::PartialScan);
    }
    for finding in &result.findings {
        if finding.schema != INTEGRITY_FINDING_SCHEMA {
            issues.push(ObservabilityIssue::SchemaMismatch("integrity-finding-schema"));
        }
        if finding.grants_mutation_authority {
            issues.push(ObservabilityIssue::MutationWithoutAuthority);
        }
        if let Some(item_ref) = finding.item_ref.as_deref()
            && !crate::fabric::valid_blake3_ref(item_ref)
        {
            issues.push(ObservabilityIssue::MalformedRef("integrity-finding-item-ref"));
        }
    }
    debug_assert!(!issues.is_empty() || !result.mutation_performed);
    debug_assert!(!issues.is_empty() || result.findings.len() <= profile.bounds.max_findings);
    issues
}

//! Structural validation of integrity plans, scan completion and scan observations.

use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn validate_integrity_plan(
    profile: &ObservationProfile,
    plan: &IntegrityPlan,
    issues: &mut impl VecSink<ObservabilityIssue>,
) {
    if plan.schema != INTEGRITY_PLAN_SCHEMA {
        issues.push_item(ObservabilityIssue::SchemaMismatch("integrity-plan-schema"));
    }
    validate_plan_refs(profile, plan, issues);
    validate_plan_bounds(profile, plan, issues);
    validate_targets(&plan.targets, issues);
    validate_ref_list("integrity-policy-ref", &plan.policy_refs, issues);
    validate_ref_list("integrity-evidence-ref", &plan.evidence_refs, issues);
    validate_plan_non_claims(&plan.non_claims, issues);
}

fn validate_plan_refs(
    profile: &ObservationProfile,
    plan: &IntegrityPlan,
    issues: &mut impl VecSink<ObservabilityIssue>,
) {
    for (field, reference) in [
        ("integrity-plan-ref", plan.plan_ref.as_str()),
        ("integrity-profile-ref", plan.profile_ref.as_str()),
        ("integrity-scope-ref", plan.scope_ref.as_str()),
        ("integrity-resource-ref", plan.resource_ref.as_str()),
    ] {
        if !crate::fabric::valid_blake3_ref(reference) {
            issues.push_item(ObservabilityIssue::MalformedRef(field));
        }
    }
    if plan.profile_ref != profile.profile_ref {
        issues.push_item(ObservabilityIssue::ProfileMismatch);
    }
}

fn validate_plan_bounds(
    profile: &ObservationProfile,
    plan: &IntegrityPlan,
    issues: &mut impl VecSink<ObservabilityIssue>,
) {
    if plan.generation == 0 {
        issues.push_item(ObservabilityIssue::ZeroBound("integrity-generation"));
    }
    if !plan.read_only {
        issues.push_item(ObservabilityIssue::PlanNotReadOnly);
        issues.push_item(ObservabilityIssue::MutationWithoutAuthority);
    }
    if plan.max_items == 0 || plan.max_items > profile.bounds.max_scan_items {
        issues.push_item(ObservabilityIssue::CollectionLimitExceeded("integrity-max-items"));
    }
    if plan.max_findings == 0 || plan.max_findings > profile.bounds.max_findings {
        issues.push_item(ObservabilityIssue::CollectionLimitExceeded("integrity-max-findings"));
    }
    if plan.targets.len() > plan.max_items || plan.targets.len() > profile.bounds.max_scan_items {
        issues.push_item(ObservabilityIssue::CollectionLimitExceeded("integrity-targets"));
    }
}

fn validate_targets(targets: &[IntegrityTarget], issues: &mut impl VecSink<ObservabilityIssue>) {
    let mut target_refs = alloc::collections::BTreeSet::new();
    for target in targets {
        if !crate::fabric::valid_blake3_ref(&target.item_ref) {
            issues.push_item(ObservabilityIssue::MalformedRef("integrity-target-ref"));
        }
        if !target_refs.insert(target.item_ref.clone()) {
            issues.push_item(ObservabilityIssue::DuplicateValue("integrity-target-ref"));
        }
        if let Some(expected_ref) = target.expected_content_ref.as_deref()
            && !crate::fabric::valid_blake3_ref(expected_ref)
        {
            issues.push_item(ObservabilityIssue::MalformedRef("integrity-expected-content-ref"));
        }
    }
}

pub(super) fn validate_completion(
    plan: &IntegrityPlan,
    observations: &[ScanObservation],
    completion: &ScanCompletion,
    issues: &mut impl VecSink<ObservabilityIssue>,
) {
    if completion.scanned_items != observations.len() || completion.declared_items != plan.targets.len() {
        issues.push_item(ObservabilityIssue::PartialScan);
    }
    if completion.scanned_items > plan.max_items || completion.declared_items > plan.max_items {
        issues.push_item(ObservabilityIssue::CollectionLimitExceeded("integrity-completion-items"));
    }
    if completion.cancelled {
        issues.push_item(ObservabilityIssue::Cancelled);
    }
    if completion.unavailable {
        issues.push_item(ObservabilityIssue::ObservationUnavailable("integrity-scan".to_string()));
    }
}

pub(super) fn index_observations<'a>(
    profile: &ObservationProfile,
    plan: &IntegrityPlan,
    observations: &'a [ScanObservation],
    issues: &mut impl VecSink<ObservabilityIssue>,
) -> alloc::collections::BTreeMap<String, &'a ScanObservation> {
    let mut index = alloc::collections::BTreeMap::new();
    if observations.len() > plan.max_items || observations.len() > profile.bounds.max_scan_items {
        issues.push_item(ObservabilityIssue::CollectionLimitExceeded("scan-observations"));
    }
    for observation in observations {
        validate_scan_observation_into(plan, observation, issues);
        if index.insert(observation.item_ref.clone(), observation).is_some() {
            issues.push_item(ObservabilityIssue::DuplicateValue("scan-observation-item"));
        }
    }
    index
}

pub fn validate_scan_observation(plan: &IntegrityPlan, observation: &ScanObservation) -> Vec<ObservabilityIssue> {
    let mut issues = Vec::new();
    validate_scan_observation_into(plan, observation, &mut issues);
    issues
}

fn validate_scan_observation_into(
    plan: &IntegrityPlan,
    observation: &ScanObservation,
    issues: &mut impl VecSink<ObservabilityIssue>,
) {
    if observation.schema != SCAN_OBSERVATION_SCHEMA {
        issues.push_item(ObservabilityIssue::SchemaMismatch("scan-observation-schema"));
    }
    validate_scan_observation_refs(observation, issues);
    if observation.plan_ref != plan.plan_ref {
        issues.push_item(ObservabilityIssue::ScanPlanMismatch);
    }
    validate_ref_list("scan-evidence-ref", &observation.evidence_refs, issues);
}

fn validate_scan_observation_refs(observation: &ScanObservation, issues: &mut impl VecSink<ObservabilityIssue>) {
    for (field, reference) in [
        ("scan-observation-ref", observation.observation_ref.as_str()),
        ("scan-plan-ref", observation.plan_ref.as_str()),
        ("scan-item-ref", observation.item_ref.as_str()),
    ] {
        if !crate::fabric::valid_blake3_ref(reference) {
            issues.push_item(ObservabilityIssue::MalformedRef(field));
        }
    }
    if let Some(content_ref) = observation.observed_content_ref.as_deref()
        && !crate::fabric::valid_blake3_ref(content_ref)
    {
        issues.push_item(ObservabilityIssue::MalformedRef("scan-observed-content-ref"));
    }
}

fn validate_ref_list(field: &'static str, refs: &[String], issues: &mut impl VecSink<ObservabilityIssue>) {
    if refs.len() > MAX_OBSERVATION_REFS {
        issues.push_item(ObservabilityIssue::CollectionLimitExceeded(field));
    }
    if refs.windows(ADJACENT_PAIR_WIDTH).any(|pair| pair[0] >= pair[1]) {
        issues.push_item(ObservabilityIssue::DuplicateValue(field));
    }
    for reference in refs {
        if !crate::fabric::valid_blake3_ref(reference) {
            issues.push_item(ObservabilityIssue::MalformedRef(field));
        }
    }
}

fn validate_plan_non_claims(claims: &[ObservabilityNonClaim], issues: &mut impl VecSink<ObservabilityIssue>) {
    let supplied = claims.iter().copied().collect::<alloc::collections::BTreeSet<_>>();
    for required in REQUIRED_OBSERVABILITY_NON_CLAIMS {
        if !supplied.contains(&required) {
            issues.push_item(ObservabilityIssue::MissingNonClaim(required.as_str()));
        }
    }
}

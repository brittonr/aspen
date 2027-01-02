use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod blocker;
mod digest;
mod order;

// r[impl molten.world_operator.plan]
pub fn plan_ops_workflow(request: &OpsWorkflowCall) -> Result<OpsWorkflowBlueprint, Vec<OpsWorkflowIssue>> {
    let mut issues = validate_ops_workflow_request(request);
    if !issues.is_empty() {
        issues.sort();
        issues.dedup();
        return Err(issues);
    }
    let ordered = order::sequence_operations(request)?;
    let operations = blocker::plan_operations(request, ordered);
    let first_blocker = operations.iter().find_map(|operation| operation.blocker.clone());
    let plan_ref =
        identify_ops_workflow_plan(request, &operations, first_blocker.as_ref()).map_err(|issue| vec![issue])?;
    debug_assert_eq!(operations.len(), request.operations.len());
    debug_assert!(!plan_ref.is_empty());
    Ok(OpsWorkflowBlueprint {
        schema: WORLD_WORKFLOW_PLAN_SCHEMA,
        plan_ref,
        request_ref: request.request_ref.clone(),
        world_ref: request.world_ref.clone(),
        branch_id: request.branch_id.clone(),
        expected_head: request.expected_head.clone(),
        expected_generation: request.expected_generation,
        policy_ref: request.policy_ref.clone(),
        authority_observation_ref: request.authority_observation_ref.clone(),
        limits_ref: request.limits.limits_ref.clone(),
        operations,
        first_blocker,
        non_claims: workflow_non_claims(),
    })
}

pub fn validate_ops_workflow_request(request: &OpsWorkflowCall) -> Vec<OpsWorkflowIssue> {
    let mut issues = Vec::with_capacity(MAX_WORLD_OPERATOR_DIAGNOSTICS);
    validate_request_shape(request, &mut issues);
    validate_limits(request, &mut issues);
    validate_profiles(request, &mut issues);
    validate_observations(request, &mut issues);
    validate_operations(request, &mut issues);
    issues.sort();
    issues.dedup();
    issues
}

// r[impl molten.world_operator.preview_apply]
pub fn admit_ops_operation_apply(
    plan: &OpsWorkflowBlueprint,
    facts: &OpsOperationCurrentFacts,
) -> Result<OpsOperationApplyAdmission, Vec<OpsWorkflowIssue>> {
    let mut issues = Vec::with_capacity(MAX_WORLD_OPERATOR_DIAGNOSTICS);
    let operation = plan.operations.iter().find(|operation| operation.operation_id == facts.operation_id);
    let Some(operation) = operation else {
        return Err(vec![OpsWorkflowIssue::ApplyOperationMissing]);
    };
    if !operation.kind.is_mutating() {
        issues.push(OpsWorkflowIssue::ApplyReadOnlyOperation);
    }
    if operation.state != OpsOperationBlueprintState::Ready {
        issues.push(OpsWorkflowIssue::ApplyProfileDenied);
    }
    compare_apply_facts(plan, operation, facts, &mut issues);
    if issues.is_empty() {
        debug_assert!(operation.kind.is_mutating());
        debug_assert_eq!(operation.state, OpsOperationBlueprintState::Ready);
        Ok(OpsOperationApplyAdmission {
            plan_ref: plan.plan_ref.clone(),
            operation_id: operation.operation_id.clone(),
            admitted: true,
        })
    } else {
        issues.sort();
        issues.dedup();
        Err(issues)
    }
}

fn compare_apply_facts(
    plan: &OpsWorkflowBlueprint,
    operation: &OpsOperationBlueprintNode,
    facts: &OpsOperationCurrentFacts,
    issues: &mut Vec<OpsWorkflowIssue>,
) {
    let initial_len = issues.len();
    if facts.plan_ref != plan.plan_ref {
        issues.push(OpsWorkflowIssue::ApplyPlanMismatch);
    }
    if facts.observed_head != plan.expected_head {
        issues.push(OpsWorkflowIssue::ApplyHeadMismatch);
    }
    if facts.observed_generation != plan.expected_generation {
        issues.push(OpsWorkflowIssue::ApplyGenerationMismatch);
    }
    if facts.policy_ref != plan.policy_ref {
        issues.push(OpsWorkflowIssue::ApplyPolicyMismatch);
    }
    if facts.authority_observation_ref != plan.authority_observation_ref {
        issues.push(OpsWorkflowIssue::ApplyAuthorityMismatch);
    }
    if facts.profile_ref != operation.profile_ref {
        issues.push(OpsWorkflowIssue::ApplyProfileMismatch);
    }
    if facts.profile_status != OpsProfileStatus::Admitted {
        issues.push(OpsWorkflowIssue::ApplyProfileDenied);
    }
    debug_assert!(issues.len() >= initial_len);
    debug_assert!(
        issues.len() > initial_len
            || (facts.plan_ref == plan.plan_ref && facts.profile_status == OpsProfileStatus::Admitted)
    );
}

fn validate_request_shape(request: &OpsWorkflowCall, issues: &mut Vec<OpsWorkflowIssue>) {
    if request.schema != WORLD_WORKFLOW_REQUEST_SCHEMA {
        issues.push(OpsWorkflowIssue::InvalidSchema);
    }
    digest::validate_ref(&request.request_ref, crate::shared::FieldTag("request"), issues);
    digest::validate_ref(&request.authority_observation_ref, crate::shared::FieldTag("authority-observation"), issues);
    digest::validate_ref(&request.limits.limits_ref, crate::shared::FieldTag("limits"), issues);
}

fn validate_limits(request: &OpsWorkflowCall, issues: &mut Vec<OpsWorkflowIssue>) {
    let initial_len = issues.len();
    let limits = &request.limits;
    let is_limits_valid = limits.max_operations > 0
        && limits.max_operations <= MAX_WORLD_OPERATOR_OPERATIONS
        && limits.max_dependencies_per_operation > 0
        && limits.max_dependencies_per_operation <= MAX_WORLD_OPERATOR_DEPENDENCIES
        && limits.max_receipt_links >= limits.max_operations
        && limits.max_receipt_links <= MAX_WORLD_OPERATOR_RECEIPT_LINKS
        && limits.max_canonical_bytes > 0
        && limits.max_canonical_bytes <= MAX_WORLD_OPERATOR_CANONICAL_BYTES;
    if !is_limits_valid {
        issues.push(OpsWorkflowIssue::InvalidLimits);
    }
    if request.operations.len() > limits.max_operations {
        issues.push(OpsWorkflowIssue::OperationLimitExceeded);
    }
    if request.profiles.len() > MAX_WORLD_OPERATOR_PROFILES {
        issues.push(OpsWorkflowIssue::ProfileLimitExceeded);
    }
    if request.observations.len() > MAX_WORLD_OPERATOR_OBSERVATIONS {
        issues.push(OpsWorkflowIssue::ObservationLimitExceeded);
    }
    debug_assert!(issues.len() >= initial_len);
    debug_assert!(issues.len() > initial_len || (is_limits_valid && request.operations.len() <= limits.max_operations));
}

fn validate_profiles(request: &OpsWorkflowCall, issues: &mut Vec<OpsWorkflowIssue>) {
    let mut profile_refs = alloc::collections::BTreeSet::new();
    for profile in &request.profiles {
        digest::validate_ref(&profile.profile_ref, crate::shared::FieldTag("profile"), issues);
        digest::validate_ref(&profile.status_ref, crate::shared::FieldTag("profile-status"), issues);
        if !profile_refs.insert(profile.profile_ref.clone()) {
            issues.push(OpsWorkflowIssue::DuplicateProfile(profile.profile_ref.clone()));
        }
    }
}

fn validate_observations(request: &OpsWorkflowCall, issues: &mut Vec<OpsWorkflowIssue>) {
    let mut observation_keys = alloc::collections::BTreeSet::new();
    for observation in &request.observations {
        digest::validate_ref(&observation.observation_ref, crate::shared::FieldTag("observation"), issues);
        digest::validate_ref(&observation.subject_ref, crate::shared::FieldTag("observation-subject"), issues);
        let key = (observation.kind, observation.subject_ref.clone());
        if !observation_keys.insert(key) {
            issues.push(OpsWorkflowIssue::DuplicateObservation(observation.observation_ref.clone()));
        }
    }
}

fn validate_operations(request: &OpsWorkflowCall, issues: &mut Vec<OpsWorkflowIssue>) {
    if request.operations.is_empty() {
        issues.push(OpsWorkflowIssue::EmptyOperations);
        return;
    }
    let operation_ids = request
        .operations
        .iter()
        .map(|operation| operation.operation_id.clone())
        .collect::<alloc::collections::BTreeSet<_>>();
    validate_duplicate_operations(request, &operation_ids, issues);
    for operation in &request.operations {
        validate_operation(request, operation, &operation_ids, issues);
    }
}

fn validate_duplicate_operations(
    request: &OpsWorkflowCall,
    operation_ids: &alloc::collections::BTreeSet<String>,
    issues: &mut Vec<OpsWorkflowIssue>,
) {
    if operation_ids.len() == request.operations.len() {
        return;
    }
    let mut seen = alloc::collections::BTreeSet::new();
    for operation in &request.operations {
        if !seen.insert(operation.operation_id.clone()) {
            issues.push(OpsWorkflowIssue::DuplicateOperation(operation.operation_id.clone()));
        }
    }
}

fn validate_operation(
    request: &OpsWorkflowCall,
    operation: &OpsOperationCall,
    operation_ids: &alloc::collections::BTreeSet<String>,
    issues: &mut Vec<OpsWorkflowIssue>,
) {
    digest::validate_ref(&operation.operation_id, crate::shared::FieldTag("operation"), issues);
    digest::validate_ref(&operation.subject_ref, crate::shared::FieldTag("operation-subject"), issues);
    digest::validate_ref(&operation.profile_ref, crate::shared::FieldTag("operation-profile"), issues);
    if operation.dependencies.len() > request.limits.max_dependencies_per_operation {
        issues.push(OpsWorkflowIssue::OperationLimitExceeded);
    }
    let mut dependencies = alloc::collections::BTreeSet::new();
    for dependency in &operation.dependencies {
        digest::validate_ref(dependency, crate::shared::FieldTag("operation-dependency"), issues);
        if !dependencies.insert(dependency.clone()) {
            issues.push(OpsWorkflowIssue::DuplicateDependency(dependency.clone()));
        }
        if !operation_ids.contains(dependency) {
            issues.push(OpsWorkflowIssue::MissingDependency(dependency.clone()));
        }
    }
}

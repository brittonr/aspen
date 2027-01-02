use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const MAX_REQUIRED_OBSERVATIONS_PER_OPERATION: usize = 7;

type ObservationRequirement = (OpsExpectedObservationKind, String, OpsWorkflowBlockerCode);

pub(super) fn plan_operations(
    request: &OpsWorkflowCall,
    ordered: Vec<OpsOperationCall>,
) -> Vec<OpsOperationBlueprintNode> {
    let expected_len = ordered.len();
    let mut blocked = alloc::collections::BTreeSet::new();
    let planned: Vec<_> = ordered
        .into_iter()
        .map(|mut operation| {
            operation.dependencies.sort();
            let gate = gate_for_operation(request, &operation, &blocked);
            if gate.is_some() {
                blocked.insert(operation.operation_id.clone());
            }
            OpsOperationBlueprintNode {
                operation_id: operation.operation_id,
                kind: operation.kind,
                subject_ref: operation.subject_ref,
                profile_ref: operation.profile_ref,
                dependencies: operation.dependencies,
                state: if gate.is_some() {
                    OpsOperationBlueprintState::Blocked
                } else {
                    OpsOperationBlueprintState::Ready
                },
                blocker: gate,
            }
        })
        .collect();
    debug_assert_eq!(planned.len(), expected_len);
    debug_assert!(blocked.len() <= planned.len());
    planned
}

fn gate_for_operation(
    request: &OpsWorkflowCall,
    operation: &OpsOperationCall,
    blocked: &alloc::collections::BTreeSet<String>,
) -> Option<OpsWorkflowBlocker> {
    if let Some(dependency) = operation.dependencies.iter().find(|dependency| blocked.contains(*dependency)) {
        return Some(gate(operation, OpsWorkflowBlockerCode::DependencyBlocked, Some(dependency.clone())));
    }
    let Some(profile) = request.profiles.iter().find(|profile| profile.profile_ref == operation.profile_ref) else {
        return Some(gate(operation, OpsWorkflowBlockerCode::ProfileUnavailable, None));
    };
    if profile.status != OpsProfileStatus::Admitted {
        return Some(profile_gate(operation, profile));
    }
    if profile.kind == OpsProfileKind::Opaque && operation.kind.is_semantic_comparison() {
        return Some(gate(
            operation,
            OpsWorkflowBlockerCode::OpaqueSemanticOperation,
            Some(profile.status_ref.clone()),
        ));
    }
    observation_gate(request, operation, profile)
}

fn profile_gate(operation: &OpsOperationCall, profile: &OpsProfileCapability) -> OpsWorkflowBlocker {
    let code = match profile.status {
        OpsProfileStatus::Admitted => OpsWorkflowBlockerCode::ProfileUnavailable,
        OpsProfileStatus::Blocked => OpsWorkflowBlockerCode::ProfileBlocked,
        OpsProfileStatus::Unsupported => OpsWorkflowBlockerCode::ProfileUnsupported,
        OpsProfileStatus::Unavailable => OpsWorkflowBlockerCode::ProfileUnavailable,
    };
    gate(operation, code, Some(profile.status_ref.clone()))
}

fn observation_gate(
    request: &OpsWorkflowCall,
    operation: &OpsOperationCall,
    profile: &OpsProfileCapability,
) -> Option<OpsWorkflowBlocker> {
    for (kind, subject, code) in required_observations(request, operation, profile) {
        let observation = find_observation(request, kind, &subject);
        if observation.is_none_or(|observation| !observation.admitted) {
            return Some(gate(operation, code, observation.map(|observation| observation.observation_ref.clone())));
        }
    }
    None
}

fn required_observations(
    request: &OpsWorkflowCall,
    operation: &OpsOperationCall,
    profile: &OpsProfileCapability,
) -> Vec<ObservationRequirement> {
    let mut required = Vec::with_capacity(MAX_REQUIRED_OBSERVATIONS_PER_OPERATION);
    required.push((
        OpsExpectedObservationKind::Profile,
        operation.profile_ref.clone(),
        OpsWorkflowBlockerCode::ProfileObservationDenied,
    ));
    if operation.kind.is_mutating() {
        required.extend([
            (
                OpsExpectedObservationKind::Head,
                request.expected_head.as_str().to_string(),
                OpsWorkflowBlockerCode::HeadObservationDenied,
            ),
            (
                OpsExpectedObservationKind::Policy,
                request.policy_ref.as_str().to_string(),
                OpsWorkflowBlockerCode::PolicyObservationDenied,
            ),
            (
                OpsExpectedObservationKind::Authority,
                operation.subject_ref.clone(),
                OpsWorkflowBlockerCode::AuthorityObservationDenied,
            ),
        ]);
    }
    append_operation_observations(operation, &mut required);
    append_profile_observation(operation, profile, &mut required);
    debug_assert!(!required.is_empty());
    debug_assert!(required.len() <= MAX_REQUIRED_OBSERVATIONS_PER_OPERATION);
    required
}

fn append_operation_observations(operation: &OpsOperationCall, required: &mut Vec<ObservationRequirement>) {
    match operation.kind {
        OpsOperationKind::Replay | OpsOperationKind::Export | OpsOperationKind::Import => {
            required.push((
                OpsExpectedObservationKind::CapsuleClosure,
                operation.subject_ref.clone(),
                OpsWorkflowBlockerCode::CapsuleIncomplete,
            ));
        }
        OpsOperationKind::Promote => {
            required.push((
                OpsExpectedObservationKind::Conflict,
                operation.subject_ref.clone(),
                OpsWorkflowBlockerCode::ConflictUnresolved,
            ));
            required.push((
                OpsExpectedObservationKind::Effect,
                operation.subject_ref.clone(),
                OpsWorkflowBlockerCode::EffectObservationDenied,
            ));
        }
        OpsOperationKind::GarbageCollectionPlan => {
            required.push((
                OpsExpectedObservationKind::Retention,
                operation.subject_ref.clone(),
                OpsWorkflowBlockerCode::RetentionObservationDenied,
            ));
        }
        OpsOperationKind::Inspect
        | OpsOperationKind::Checkpoint
        | OpsOperationKind::Branch
        | OpsOperationKind::Run
        | OpsOperationKind::Diff
        | OpsOperationKind::Conflicts
        | OpsOperationKind::Simulate
        | OpsOperationKind::Verify => {}
    }
}

fn append_profile_observation(
    operation: &OpsOperationCall,
    profile: &OpsProfileCapability,
    required: &mut Vec<ObservationRequirement>,
) {
    match profile.kind {
        OpsProfileKind::WitnessedHead => required.push((
            OpsExpectedObservationKind::Witness,
            operation.subject_ref.clone(),
            OpsWorkflowBlockerCode::WitnessUnavailable,
        )),
        OpsProfileKind::ExecutableExtent => required.push((
            OpsExpectedObservationKind::ExecutableExtent,
            operation.subject_ref.clone(),
            OpsWorkflowBlockerCode::ExecutableExtentUnavailable,
        )),
        OpsProfileKind::Logical | OpsProfileKind::Opaque => {}
    }
}

fn find_observation<'a>(
    request: &'a OpsWorkflowCall,
    kind: OpsExpectedObservationKind,
    subject_ref: &str,
) -> Option<&'a OpsExpectedObservation> {
    request.observations.iter().find(|observation| {
        observation.kind == kind
            && observation.subject_ref == subject_ref
            && (kind != OpsExpectedObservationKind::Authority
                || observation.observation_ref == request.authority_observation_ref)
    })
}

fn gate(
    operation: &OpsOperationCall,
    code: OpsWorkflowBlockerCode,
    evidence_ref: Option<String>,
) -> OpsWorkflowBlocker {
    OpsWorkflowBlocker {
        operation_id: operation.operation_id.clone(),
        code,
        evidence_ref,
    }
}

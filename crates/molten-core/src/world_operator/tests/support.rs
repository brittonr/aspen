use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const EXPECTED_GENERATION: u64 = 7;
pub(super) const STALE_GENERATION: u64 = EXPECTED_GENERATION + 1;

pub(super) fn assert_receipt_issue(plan: &OpsWorkflowBlueprint, link: OpsVoucherLink, expected: OpsWorkflowIssue) {
    let issues = build_ops_workflow_voucher(plan, vec![link], None).expect_err("receipt overclaim denied");
    assert!(issues.contains(&expected), "issues={issues:?}");
}

#[derive(Clone, Copy)]
struct WorkflowRefs<'a> {
    world_ref: &'a str,
    profile_ref: &'a str,
}

pub(super) fn logical_request() -> OpsWorkflowCall {
    let world_ref = reference("logical-world");
    let profile_ref = reference("logical-profile");
    let refs = WorkflowRefs {
        world_ref: &world_ref,
        profile_ref: &profile_ref,
    };
    let mut request = request_base(refs, OpsProfileKind::Logical);
    let mut prior = None;
    for kind in OpsOperationKind::all_for_tests() {
        let operation_id = reference(&format!("operation:{}", kind.as_str()));
        let dependencies = prior.into_iter().collect();
        request.operations.push(OpsOperationCall {
            operation_id: operation_id.clone(),
            kind,
            subject_ref: world_ref.clone(),
            profile_ref: profile_ref.clone(),
            dependencies,
        });
        prior = Some(operation_id);
    }
    add_standard_observations(&mut request, refs);
    debug_assert_eq!(request.operations.len(), OpsOperationKind::all_for_tests().len());
    debug_assert!(!request.observations.is_empty());
    request
}

pub(super) fn single_operation_request(kind: OpsOperationKind, profile_kind: OpsProfileKind) -> OpsWorkflowCall {
    let world_ref = reference("single-world");
    let profile_ref = reference(&format!("single-profile:{}", profile_kind.as_str()));
    let refs = WorkflowRefs {
        world_ref: &world_ref,
        profile_ref: &profile_ref,
    };
    let mut request = request_base(refs, profile_kind);
    request.operations.push(OpsOperationCall {
        operation_id: reference(&format!("single-operation:{}", kind.as_str())),
        kind,
        subject_ref: world_ref.clone(),
        profile_ref: profile_ref.clone(),
        dependencies: Vec::new(),
    });
    add_standard_observations(&mut request, refs);
    add_kind_observations(&mut request, kind, &world_ref);
    request
}

fn add_kind_observations(request: &mut OpsWorkflowCall, kind: OpsOperationKind, world_ref: &str) {
    match kind {
        OpsOperationKind::Promote => {
            add_observation(request, OpsExpectedObservationKind::Conflict, world_ref, true);
            add_observation(request, OpsExpectedObservationKind::Effect, world_ref, true);
        }
        OpsOperationKind::Replay | OpsOperationKind::Export | OpsOperationKind::Import => {
            add_observation(request, OpsExpectedObservationKind::CapsuleClosure, world_ref, true);
        }
        OpsOperationKind::GarbageCollectionPlan => {
            add_observation(request, OpsExpectedObservationKind::Retention, world_ref, true);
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

fn request_base(refs: WorkflowRefs<'_>, profile_kind: OpsProfileKind) -> OpsWorkflowCall {
    OpsWorkflowCall {
        schema: WORLD_WORKFLOW_REQUEST_SCHEMA.to_string(),
        request_ref: reference("workflow-request"),
        world_ref: crate::world_commit::WorldCommitRef::new(refs.world_ref.to_string()).expect("world ref"),
        branch_id: crate::world_head::TipBranchId::new("world/operator-candidate".to_string()).expect("branch id"),
        expected_head: crate::world_commit::WorldCommitRef::new(refs.world_ref.to_string()).expect("expected head"),
        expected_generation: EXPECTED_GENERATION,
        policy_ref: crate::world_head::WorldHeadPolicyRef::new(reference("world-policy")).expect("policy ref"),
        authority_observation_ref: reference("authority-observation"),
        limits: OpsWorkflowLimits::standard(reference("workflow-limits")),
        profiles: vec![OpsProfileCapability {
            profile_ref: refs.profile_ref.to_string(),
            kind: profile_kind,
            status: OpsProfileStatus::Admitted,
            status_ref: reference("profile-status"),
        }],
        observations: Vec::new(),
        operations: Vec::new(),
    }
}

fn add_standard_observations(request: &mut OpsWorkflowCall, refs: WorkflowRefs<'_>) {
    add_observation(request, OpsExpectedObservationKind::Profile, refs.profile_ref, true);
    add_observation(request, OpsExpectedObservationKind::Head, refs.world_ref, true);
    let policy_ref = request.policy_ref.as_str().to_string();
    add_observation(request, OpsExpectedObservationKind::Policy, &policy_ref, true);
    add_observation(request, OpsExpectedObservationKind::Authority, refs.world_ref, true);
    add_observation(request, OpsExpectedObservationKind::Conflict, refs.world_ref, true);
    add_observation(request, OpsExpectedObservationKind::Effect, refs.world_ref, true);
    add_observation(request, OpsExpectedObservationKind::CapsuleClosure, refs.world_ref, true);
    add_observation(request, OpsExpectedObservationKind::Retention, refs.world_ref, true);
}

pub(super) fn add_observation(
    request: &mut OpsWorkflowCall,
    kind: OpsExpectedObservationKind,
    subject_ref: &str,
    admitted: bool,
) {
    if request
        .observations
        .iter()
        .any(|observation| observation.kind == kind && observation.subject_ref == subject_ref)
    {
        return;
    }
    let observation_ref = if kind == OpsExpectedObservationKind::Authority {
        request.authority_observation_ref.clone()
    } else {
        reference(&format!("observation:{}:{subject_ref}", kind.as_str()))
    };
    let before_len = request.observations.len();
    request.observations.push(OpsExpectedObservation {
        kind,
        observation_ref,
        subject_ref: subject_ref.to_string(),
        admitted,
    });
    debug_assert_eq!(request.observations.len(), before_len.saturating_add(1));
    debug_assert!(request.observations.last().is_some_and(|item| item.kind == kind && item.subject_ref == subject_ref));
}

pub(super) fn current_facts(
    plan: &OpsWorkflowBlueprint,
    operation: &OpsOperationBlueprintNode,
) -> OpsOperationCurrentFacts {
    OpsOperationCurrentFacts {
        plan_ref: plan.plan_ref.clone(),
        operation_id: operation.operation_id.clone(),
        observed_head: plan.expected_head.clone(),
        observed_generation: plan.expected_generation,
        policy_ref: plan.policy_ref.clone(),
        authority_observation_ref: plan.authority_observation_ref.clone(),
        profile_ref: operation.profile_ref.clone(),
        profile_status: OpsProfileStatus::Admitted,
    }
}

pub(super) fn completed_link(operation: &OpsOperationBlueprintNode, role: OpsVoucherRole) -> OpsVoucherLink {
    OpsVoucherLink {
        operation_id: operation.operation_id.clone(),
        kind: operation.kind,
        owner: operation.kind.owner(),
        role,
        component_ref: reference(&format!("component:{}:{}", operation.kind.as_str(), role.as_str())),
        state: OpsComponentCompletionState::Complete,
        sensitive_material_present: false,
        claims_authority: false,
        claims_deletion_authority: false,
    }
}

pub(super) fn reference(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

impl OpsOperationKind {
    pub(super) fn all_for_tests() -> Vec<Self> {
        vec![
            Self::Inspect,
            Self::Checkpoint,
            Self::Branch,
            Self::Simulate,
            Self::Run,
            Self::Diff,
            Self::Conflicts,
            Self::Replay,
            Self::Verify,
            Self::Promote,
            Self::Export,
            Self::Import,
            Self::GarbageCollectionPlan,
        ]
    }
}

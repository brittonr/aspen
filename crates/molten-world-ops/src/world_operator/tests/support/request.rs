use molten_core::world_operator::*;

const EXPECTED_GENERATION: u64 = 11;
pub(crate) const STALE_GENERATION: u64 = EXPECTED_GENERATION + 1;

pub(crate) fn logical_call() -> OpsWorkflowCall {
    let world_ref = reference("logical-world");
    let profile_ref = reference("logical-profile");
    let scope = CallScope {
        world_ref: &world_ref,
        profile_ref: &profile_ref,
    };
    let mut request = call_base(scope, OpsProfileKind::Logical);
    let mut prior = None;
    for kind in operation_kinds() {
        let operation_id = reference(&format!("logical-operation:{}", kind.as_str()));
        request.operations.push(OpsOperationCall {
            operation_id: operation_id.clone(),
            kind,
            subject_ref: world_ref.clone(),
            profile_ref: profile_ref.clone(),
            dependencies: prior.into_iter().collect(),
        });
        prior = Some(operation_id);
    }
    add_observations(&mut request, scope);
    assert!(!request.operations.is_empty());
    assert!(!request.observations.is_empty());
    request
}

pub(crate) fn single_call(kind: OpsOperationKind, profile_kind: OpsProfileKind) -> OpsWorkflowCall {
    let world_ref = reference("single-world");
    let profile_ref = reference(&format!("single-profile:{}", profile_kind.as_str()));
    let scope = CallScope {
        world_ref: &world_ref,
        profile_ref: &profile_ref,
    };
    let mut request = call_base(scope, profile_kind);
    request.operations.push(OpsOperationCall {
        operation_id: reference(&format!("single-operation:{}", kind.as_str())),
        kind,
        subject_ref: world_ref.clone(),
        profile_ref: profile_ref.clone(),
        dependencies: Vec::new(),
    });
    add_observations(&mut request, scope);
    add_profile_observation(&mut request, profile_kind, &world_ref);
    request
}

fn add_profile_observation(request: &mut OpsWorkflowCall, profile_kind: OpsProfileKind, world_ref: &str) {
    match profile_kind {
        OpsProfileKind::WitnessedHead => add_observation(request, OpsExpectedObservationKind::Witness, world_ref),
        OpsProfileKind::ExecutableExtent => {
            add_observation(request, OpsExpectedObservationKind::ExecutableExtent, world_ref)
        }
        OpsProfileKind::Logical | OpsProfileKind::Opaque => {}
    }
}

#[derive(Clone, Copy)]
struct CallScope<'a> {
    world_ref: &'a str,
    profile_ref: &'a str,
}

fn call_base(scope: CallScope<'_>, profile_kind: OpsProfileKind) -> OpsWorkflowCall {
    OpsWorkflowCall {
        schema: WORLD_WORKFLOW_REQUEST_SCHEMA.to_string(),
        request_ref: reference("shell-request"),
        world_ref: molten_core::world_commit::WorldCommitRef::new(scope.world_ref.to_string()).expect("world ref"),
        branch_id: molten_core::world_head::TipBranchId::new("world/operator-dogfood".to_string()).expect("branch id"),
        expected_head: molten_core::world_commit::WorldCommitRef::new(scope.world_ref.to_string()).expect("head ref"),
        expected_generation: EXPECTED_GENERATION,
        policy_ref: molten_core::world_head::WorldHeadPolicyRef::new(reference("shell-policy")).expect("policy ref"),
        authority_observation_ref: reference("shell-authority-observation"),
        limits: OpsWorkflowLimits::standard(reference("shell-limits")),
        profiles: vec![OpsProfileCapability {
            profile_ref: scope.profile_ref.to_string(),
            kind: profile_kind,
            status: OpsProfileStatus::Admitted,
            status_ref: reference("shell-profile-status"),
        }],
        observations: Vec::new(),
        operations: Vec::new(),
    }
}

fn add_observations(request: &mut OpsWorkflowCall, scope: CallScope<'_>) {
    add_observation(request, OpsExpectedObservationKind::Profile, scope.profile_ref);
    add_observation(request, OpsExpectedObservationKind::Head, scope.world_ref);
    let policy_ref = request.policy_ref.as_str().to_string();
    add_observation(request, OpsExpectedObservationKind::Policy, &policy_ref);
    add_observation(request, OpsExpectedObservationKind::Authority, scope.world_ref);
    add_observation(request, OpsExpectedObservationKind::Conflict, scope.world_ref);
    add_observation(request, OpsExpectedObservationKind::Effect, scope.world_ref);
    add_observation(request, OpsExpectedObservationKind::CapsuleClosure, scope.world_ref);
    add_observation(request, OpsExpectedObservationKind::Retention, scope.world_ref);
}

fn add_observation(request: &mut OpsWorkflowCall, kind: OpsExpectedObservationKind, subject_ref: &str) {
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
        reference(&format!("shell-observation:{}:{subject_ref}", kind.as_str()))
    };
    assert!(!subject_ref.is_empty());
    assert!(!observation_ref.is_empty());
    request.observations.push(OpsExpectedObservation {
        kind,
        observation_ref,
        subject_ref: subject_ref.to_string(),
        admitted: true,
    });
}

pub(crate) fn mutating_operation_count(plan: &OpsWorkflowBlueprint) -> usize {
    plan.operations.iter().filter(|operation| operation.kind.is_mutating()).count()
}

pub(crate) fn operation_kinds() -> Vec<OpsOperationKind> {
    vec![
        OpsOperationKind::Inspect,
        OpsOperationKind::Checkpoint,
        OpsOperationKind::Branch,
        OpsOperationKind::Simulate,
        OpsOperationKind::Run,
        OpsOperationKind::Diff,
        OpsOperationKind::Conflicts,
        OpsOperationKind::Replay,
        OpsOperationKind::Verify,
        OpsOperationKind::Promote,
        OpsOperationKind::Export,
        OpsOperationKind::Import,
        OpsOperationKind::GarbageCollectionPlan,
    ]
}

pub(crate) fn reference(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

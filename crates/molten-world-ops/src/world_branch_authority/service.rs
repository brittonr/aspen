use super::ports::*;
use super::records::*;

const LINEAR_OPERATION_DOMAIN: &str = "onixresearch.molten.world-branch-authority.linear-operation.v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineageGovExecution {
    pub plan: molten_core::world_branch_authority::LineageGovPlan,
    pub realization: Option<molten_core::world_branch_authority::LineageRealizationObservation>,
    pub activation: Option<molten_core::world_branch_authority::LineageActivationDecision>,
    pub activation_outcome: Option<ActivationOutcome>,
    pub receipt_refs: Vec<String>,
}

// r[impl molten.world_branch_authority.activation]
// r[impl molten.world_branch_authority.linear]
// r[impl molten.world_branch_authority.simulation]
pub fn execute_lineage_gov<R: WorldBranchAuthorityRuntime>(
    facts: &molten_core::world_branch_authority::LineageGovFacts,
    runtime: &mut R,
) -> molten_node_host::error::Result<LineageGovExecution> {
    let policy_observation = runtime.observe_policy()?;
    let initial_current = runtime.observe_authority(facts)?;
    let mut plan = molten_core::world_branch_authority::plan_lineage_gov(
        policy_observation.policy_json.as_str(),
        facts,
        &initial_current,
    );
    let is_policy_ref_current = molten_core::world_branch_authority::valid_content_ref(&policy_observation.policy_ref)
        && (!plan.allowed || policy_observation.policy_ref == plan.policy_ref);
    if !policy_observation.current || policy_observation.generation != facts.policy_generation || !is_policy_ref_current
    {
        plan = molten_core::world_branch_authority::deny_lineage_gov_plan(
            plan,
            molten_core::world_branch_authority::LineageGovDiagnostic::PolicyStale,
        );
    }

    let mut receipt_refs = Vec::new();
    publish(runtime, &plan_receipt(&plan), &mut receipt_refs)?;
    if !plan.allowed {
        return Ok(LineageGovExecution {
            plan,
            realization: None,
            activation: None,
            activation_outcome: None,
            receipt_refs,
        });
    }

    let mut realization = realize(&plan, runtime)?;
    if plan.mode == Some(molten_core::world_branch_authority::LineageMode::Linear) {
        recheck_linear_ownership(&plan, &mut realization, runtime)?;
    }
    let activation_policy = runtime.observe_policy()?;
    let mut activation_current = runtime.observe_authority(facts)?;
    if !policy_matches_plan(&activation_policy, &plan, facts.policy_generation) {
        activation_current.policy_current = false;
    }
    let activation =
        molten_core::world_branch_authority::decide_lineage_enablement(&plan, &realization, &activation_current);
    publish(runtime, &activation_receipt(&plan, &realization, &activation), &mut receipt_refs)?;
    let activation_outcome = if activation.allowed {
        let attempted = runtime.activate(&activation)?;
        let observed = if attempted == ActivationOutcome::Unknown {
            runtime.reconcile_activation(&activation)?
        } else {
            attempted
        };
        Some(observed)
    } else {
        None
    };
    if let Some(outcome) = activation_outcome {
        publish(runtime, &activation_outcome_receipt(&plan, &realization, &activation, outcome), &mut receipt_refs)?;
    }
    debug_assert!(plan.allowed);
    debug_assert!(!receipt_refs.is_empty());
    Ok(LineageGovExecution {
        plan,
        realization: Some(realization),
        activation: Some(activation),
        activation_outcome,
        receipt_refs,
    })
}

fn policy_matches_plan(
    policy: &CurrentPolicyObservation,
    plan: &molten_core::world_branch_authority::LineageGovPlan,
    expected_generation: u64,
) -> bool {
    policy.current
        && policy.generation == expected_generation
        && policy.policy_ref == plan.policy_ref
        && molten_core::world_branch_authority::valid_content_ref(&policy.policy_ref)
}

fn recheck_linear_ownership<R: LinearAuthorityTransferPort>(
    plan: &molten_core::world_branch_authority::LineageGovPlan,
    realization: &mut molten_core::world_branch_authority::LineageRealizationObservation,
    runtime: &mut R,
) -> molten_node_host::error::Result<()> {
    let ownership = runtime.observe_ownership(plan)?;
    let expected_generation = realization.transfer_generation;
    let is_current = ownership.capability_ref == plan.capability_ref
        && Some(ownership.generation) == expected_generation
        && !ownership.source_active
        && !ownership.destination_active
        && molten_core::world_branch_authority::valid_content_ref(&ownership.observation_ref);
    if is_current {
        realization.source_active = ownership.source_active;
        realization.destination_active = ownership.destination_active;
        realization.transfer_generation = Some(ownership.generation);
    } else {
        realization.source_active = true;
        realization.transfer_generation = None;
    }
    Ok(())
}

fn realize<R: WorldBranchAuthorityRuntime>(
    plan: &molten_core::world_branch_authority::LineageGovPlan,
    runtime: &mut R,
) -> molten_node_host::error::Result<molten_core::world_branch_authority::LineageRealizationObservation> {
    match plan.mode {
        Some(
            molten_core::world_branch_authority::LineageMode::Copyable
            | molten_core::world_branch_authority::LineageMode::Attenuated
            | molten_core::world_branch_authority::LineageMode::ReplaceBeforeActivation,
        ) => runtime.realize_destination_grant(plan),
        Some(molten_core::world_branch_authority::LineageMode::Linear) => realize_linear(plan, runtime),
        Some(molten_core::world_branch_authority::LineageMode::SimulationOnly) => runtime.bind_simulation(plan),
        Some(molten_core::world_branch_authority::LineageMode::PromotionGated) => realize_promotion(plan, runtime),
        Some(molten_core::world_branch_authority::LineageMode::NonBranchable) | None => {
            Err(molten_node_host::error::Failure::invalid_harness("branch-authority denied plan cannot be realized"))
        }
    }
}

fn realize_linear<R: WorldBranchAuthorityRuntime>(
    plan: &molten_core::world_branch_authority::LineageGovPlan,
    runtime: &mut R,
) -> molten_node_host::error::Result<molten_core::world_branch_authority::LineageRealizationObservation> {
    let ownership = runtime.observe_ownership(plan)?;
    let has_expected_owner = ownership.capability_ref == plan.capability_ref
        && ownership.generation != 0
        && molten_core::world_branch_authority::valid_content_ref(&ownership.observation_ref);
    let is_source_only = ownership.source_active && !ownership.destination_active;
    if !has_expected_owner || !is_source_only {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "linear branch-authority ownership is stale or ambiguous",
        ));
    }
    let operation_ref = linear_operation_ref(plan, ownership.generation)?;
    let successor_generation = ownership.generation.checked_add(1).ok_or_else(|| {
        molten_node_host::error::Failure::invalid_harness("linear branch-authority generation overflow")
    })?;
    let observation = match runtime.transfer(plan, ownership.generation, operation_ref.as_str())? {
        LinearTransferOutcome::Committed(observation) => *observation,
        LinearTransferOutcome::Denied => {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "linear branch-authority transfer was denied",
            ));
        }
        LinearTransferOutcome::Unknown => {
            runtime.reconcile_transfer(plan, operation_ref.as_str())?.ok_or_else(|| {
                molten_node_host::error::Failure::invalid_harness("linear branch-authority transfer outcome is unknown")
            })?
        }
    };
    let is_transfer_match =
        observation.operation_ref == operation_ref && observation.transfer_generation == Some(successor_generation);
    let has_active_side = observation.source_active || observation.destination_active;
    if !is_transfer_match || has_active_side {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "linear branch-authority transfer observation is crossed or ambiguous",
        ));
    }
    debug_assert_eq!(observation.operation_ref, operation_ref);
    debug_assert_eq!(observation.transfer_generation, Some(successor_generation));
    Ok(observation)
}

fn realize_promotion<R: PromotionReservationPort>(
    plan: &molten_core::world_branch_authority::LineageGovPlan,
    runtime: &mut R,
) -> molten_node_host::error::Result<molten_core::world_branch_authority::LineageRealizationObservation> {
    let admission = runtime.admit_promotion_reservation(plan)?;
    let evidence_refs = vec![
        admission.promotion_plan_ref.clone(),
        admission.reservation_ref.clone(),
        admission.admission_ref.clone(),
    ];
    debug_assert_eq!(evidence_refs.len(), 3);
    debug_assert!(!plan.plan_ref.is_empty());
    Ok(molten_core::world_branch_authority::LineageRealizationObservation {
        plan_ref: plan.plan_ref.clone(),
        policy_ref: plan.policy_ref.clone(),
        capability_ref: plan.capability_ref.clone(),
        operation_ref: admission.admission_ref.clone(),
        evidence_refs,
        destination_scope: plan.destination_scope.clone(),
        destination_grant_current: admission.reservation_committed && admission.complete_reservation_set,
        source_active: true,
        destination_active: false,
        transfer_generation: None,
        simulation_adapter_ref: None,
        simulation_adapter_deterministic: false,
        release_reservation_ref: Some(admission.reservation_ref.clone()),
        promotion_admission: Some(admission),
        bearer_material_present: false,
        receipt_claims_authority: false,
    })
}

fn linear_operation_ref(
    plan: &molten_core::world_branch_authority::LineageGovPlan,
    generation: u64,
) -> molten_node_host::error::Result<String> {
    let mut hasher = blake3::Hasher::new_derive_key(LINEAR_OPERATION_DOMAIN);
    for value in [plan.plan_ref.as_str(), plan.capability_ref.as_str()] {
        let length_bytes = u64::try_from(value.len()).map_err(|_| {
            molten_node_host::error::Failure::invalid_harness("branch authority operation ref length exceeds u64")
        })?;
        hasher.update(&length_bytes.to_le_bytes());
        hasher.update(value.as_bytes());
    }
    hasher.update(&generation.to_le_bytes());
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}

fn publish<R: BranchAuthorityReceiptPort>(
    runtime: &mut R,
    receipt: &LineageGovReceipt,
    receipt_refs: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> molten_node_host::error::Result<()> {
    let (receipt_ref, bytes) = encode_receipt(receipt)?;
    runtime.publish_receipt(receipt_ref.as_str(), &bytes)?;
    receipt_refs.push_item(receipt_ref);
    Ok(())
}

pub const fn action_requires_promotion(action: molten_core::world_branch_authority::LineageAction) -> bool {
    matches!(action, molten_core::world_branch_authority::LineageAction::Promote)
}

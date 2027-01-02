#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedClaim {
    pub operation_id: String,
    pub transition: crate::world_head::TipTransitionPlan,
    pub selected_profile: super::domain::AssuranceProfile,
    pub retained: super::domain::RetainedWitnessState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageInput {
    pub staged: StagedClaim,
    pub authenticated: bool,
    pub authority: crate::world_head::TipAuthorityObservation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WitnessRequestPlan {
    pub operation_id: String,
    pub subject: super::domain::WitnessSubject,
}

// r[impl molten.world_witness.finalization]
pub fn plan_stage(input: &StageInput) -> Result<WitnessRequestPlan, super::domain::WitnessIssue> {
    super::bounds::validate_stage(&input.staged)?;
    let transition = &input.staged.transition;
    if input.staged.operation_id.is_empty() || !input.authenticated {
        return Err(super::domain::WitnessIssue::InvalidStage);
    }
    validate_transition(transition)?;
    validate_authority(&input.authority, transition)?;
    if matches!(input.staged.retained, super::domain::RetainedWitnessState::Missing) {
        return Err(super::domain::WitnessIssue::MissingHighestState);
    }
    if input.staged.selected_profile == super::domain::AssuranceProfile::LocalGenerationV1
        && matches!(input.staged.retained, super::domain::RetainedWitnessState::Present(_))
    {
        return Err(super::domain::WitnessIssue::ProfileDowngrade);
    }
    debug_assert!(input.authenticated);
    debug_assert!(!input.staged.operation_id.is_empty());
    Ok(WitnessRequestPlan {
        operation_id: input.staged.operation_id.clone(),
        subject: subject(&input.staged),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinalizationInput {
    pub staged: StagedClaim,
    pub durable_stage: Option<StagedClaim>,
    pub current_head: Option<crate::world_head::TipState>,
    pub authority: crate::world_head::TipAuthorityObservation,
    pub currentness: super::domain::CurrentnessInput,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinalizationPlan {
    pub transition: crate::world_head::TipTransitionPlan,
    pub currentness: super::domain::CurrentnessAdmission,
    pub operation_id: String,
}

/// Must be evaluated from observations read inside the local mutation boundary.
// r[impl molten.world_witness.finalization]
pub fn plan_finalization(input: &FinalizationInput) -> Result<FinalizationPlan, super::domain::WitnessIssue> {
    super::bounds::validate_stage(&input.staged)?;
    if let Some(staged) = &input.durable_stage {
        super::bounds::validate_stage(staged)?;
    }
    super::bounds::validate(&input.currentness)?;
    if input.durable_stage.as_ref() != Some(&input.staged) {
        return Err(super::domain::WitnessIssue::InvalidStage);
    }
    if input.current_head != input.staged.transition.before {
        return Err(super::domain::WitnessIssue::LocalConflict);
    }
    validate_transition(&input.staged.transition)?;
    validate_authority(&input.authority, &input.staged.transition)?;
    let expected_generation = input.current_head.as_ref().map_or(0, |head| head.generation);
    let is_currentness_mismatch = [
        input.currentness.subject != subject(&input.staged),
        input.currentness.operation_id != input.staged.operation_id,
        input.currentness.selected_profile != input.staged.selected_profile,
        input.currentness.retained != input.staged.retained,
        input.currentness.local_generation != expected_generation,
    ]
    .contains(&true);
    if is_currentness_mismatch {
        return Err(super::domain::WitnessIssue::InvalidStage);
    }
    let currentness = super::validation::validate_currentness(&input.currentness)?;
    debug_assert_eq!(input.durable_stage.as_ref(), Some(&input.staged));
    debug_assert_eq!(input.current_head, input.staged.transition.before);
    Ok(FinalizationPlan {
        transition: input.staged.transition.clone(),
        currentness,
        operation_id: input.staged.operation_id.clone(),
    })
}

fn validate_transition(transition: &crate::world_head::TipTransitionPlan) -> Result<(), super::domain::WitnessIssue> {
    let generation = transition.before.as_ref().map_or(0, |before| before.generation);
    if generation.checked_add(1) != Some(transition.after.generation)
        || transition.before.as_ref().is_some_and(|before| {
            before.branch_id != transition.after.branch_id || before.branch_class != transition.after.branch_class
        })
    {
        return Err(super::domain::WitnessIssue::InvalidStage);
    }
    Ok(())
}

fn validate_authority(
    authority: &crate::world_head::TipAuthorityObservation,
    transition: &crate::world_head::TipTransitionPlan,
) -> Result<(), super::domain::WitnessIssue> {
    let generation = transition.before.as_ref().map_or(0, |before| before.generation);
    if !authority.admitted
        || authority.policy_ref != transition.after.policy_ref
        || authority.observed_generation != generation
    {
        return Err(super::domain::WitnessIssue::AuthorityDenied);
    }
    Ok(())
}

pub fn subject(staged: &StagedClaim) -> super::domain::WitnessSubject {
    super::domain::WitnessSubject {
        branch_id: staged.transition.after.branch_id.clone(),
        claim_ref: staged.transition.claim_ref.clone(),
        generation: staged.transition.after.generation,
    }
}

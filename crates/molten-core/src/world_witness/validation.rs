// r[impl molten.world_witness.currentness]
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
pub fn validate_currentness(
    input: &super::domain::CurrentnessInput,
) -> Result<super::domain::CurrentnessAdmission, super::domain::WitnessIssue> {
    super::bounds::validate(input)?;
    if matches!(input.retained, super::domain::RetainedWitnessState::Missing) {
        return Err(super::domain::WitnessIssue::MissingHighestState);
    }
    if input.selected_profile < input.policy.required_profile
        || (input.selected_profile == super::domain::AssuranceProfile::LocalGenerationV1
            && matches!(input.retained, super::domain::RetainedWitnessState::Present(_)))
    {
        return Err(super::domain::WitnessIssue::ProfileDowngrade);
    }
    if input.subject.generation < input.local_generation {
        return Err(super::domain::WitnessIssue::StaleGeneration);
    }
    if input.selected_profile == super::domain::AssuranceProfile::LocalGenerationV1 {
        return Ok(super::domain::CurrentnessAdmission {
            profile: input.selected_profile,
            highest: None,
        });
    }
    let observation = available(input)?;
    validate_binding(input, observation)?;
    validate_checkpoint(input, observation)?;
    validate_retained(input, observation)?;
    debug_assert!(input.subject.generation >= input.local_generation);
    debug_assert!(input.selected_profile >= input.policy.required_profile);
    Ok(super::domain::CurrentnessAdmission {
        profile: input.selected_profile,
        highest: Some(super::domain::HighestWitnessState {
            subject: input.subject.clone(),
            checkpoint: observation.checkpoint.clone(),
            consistency_predecessor: observation.consistency.predecessor.clone(),
            quorum: observation.quorum.witnesses.clone(),
        }),
    })
}

/// Final receipts require committed external currentness, not a reservation.
pub fn validate_committed_currentness(
    input: &super::domain::CurrentnessInput,
) -> Result<super::domain::CurrentnessAdmission, super::domain::WitnessIssue> {
    let admission = validate_currentness(input)?;
    if input.selected_profile == super::domain::AssuranceProfile::IndependentWitnessV1
        && available(input)?.current_head.phase != super::domain::CurrentHeadPhase::Committed
    {
        return Err(super::domain::WitnessIssue::MissingCurrentness);
    }
    Ok(admission)
}

fn available(
    input: &super::domain::CurrentnessInput,
) -> Result<&super::domain::AvailableWitnessObservation, super::domain::WitnessIssue> {
    match input.observation.as_ref() {
        Some(super::domain::WitnessObservation::Available(value)) => Ok(value),
        Some(super::domain::WitnessObservation::Fork { .. }) => Err(super::domain::WitnessIssue::Fork),
        Some(super::domain::WitnessObservation::Unavailable {
            append_may_have_occurred: true,
        }) => Err(super::domain::WitnessIssue::UncertainAppend),
        Some(super::domain::WitnessObservation::Unavailable { .. }) => Err(super::domain::WitnessIssue::Unavailable),
        None => Err(super::domain::WitnessIssue::MissingCurrentness),
    }
}

// r[impl molten.world_witness.provider_boundary]
fn validate_binding(
    input: &super::domain::CurrentnessInput,
    value: &super::domain::AvailableWitnessObservation,
) -> Result<(), super::domain::WitnessIssue> {
    let contract = &input.policy.provider;
    if [
        &contract.provider_id,
        &contract.contract_id,
        &contract.source_revision,
        &contract.license,
    ]
    .iter()
    .any(|field| field.trim().is_empty())
    {
        return Err(super::domain::WitnessIssue::InvalidContract);
    }
    if &value.contract != contract || value.checkpoint.provider_id != contract.provider_id {
        return Err(super::domain::WitnessIssue::ProviderSubstitution);
    }
    if value.append.subject != input.subject
        || value.inclusion.subject != input.subject
        || value.current_head.subject != input.subject
    {
        return Err(super::domain::WitnessIssue::DomainSubstitution);
    }
    if input.operation_id.is_empty() || value.append.operation_id != input.operation_id {
        return Err(super::domain::WitnessIssue::OperationSubstitution);
    }
    if !value.append.accepted
        || !value.inclusion.verified
        || value.inclusion.checkpoint_id != value.checkpoint.checkpoint_id
    {
        return Err(super::domain::WitnessIssue::InvalidInclusion);
    }
    if !value.current_head.verified || value.current_head.checkpoint_id != value.checkpoint.checkpoint_id {
        return Err(super::domain::WitnessIssue::MissingCurrentness);
    }
    debug_assert_eq!(&value.contract, contract);
    debug_assert_eq!(value.append.operation_id, input.operation_id);
    Ok(())
}

fn validate_checkpoint(
    input: &super::domain::CurrentnessInput,
    value: &super::domain::AvailableWitnessObservation,
) -> Result<(), super::domain::WitnessIssue> {
    let checkpoint = &value.checkpoint;
    if !checkpoint.signature_verified || checkpoint.checkpoint_id.is_empty() {
        return Err(super::domain::WitnessIssue::InvalidCheckpoint);
    }
    if checkpoint.observed_at > input.now || input.now.saturating_sub(checkpoint.observed_at) > input.policy.maximum_age
    {
        return Err(super::domain::WitnessIssue::StaleCheckpoint);
    }
    if !value.consistency.verified || value.consistency.checkpoint_id != checkpoint.checkpoint_id {
        return Err(super::domain::WitnessIssue::FailedConsistency);
    }
    let is_quorum_bound = value.quorum.verified && value.quorum.checkpoint_id == checkpoint.checkpoint_id;
    let has_valid_members = input.policy.minimum_quorum > 0
        && value.quorum.witnesses.len() >= input.policy.minimum_quorum
        && value.quorum.witnesses.is_subset(&input.policy.allowed_witnesses);
    if !is_quorum_bound || !has_valid_members {
        return Err(super::domain::WitnessIssue::InsufficientQuorum);
    }
    debug_assert!(checkpoint.observed_at <= input.now);
    debug_assert!(value.quorum.witnesses.len() >= input.policy.minimum_quorum);
    Ok(())
}

fn validate_retained(
    input: &super::domain::CurrentnessInput,
    value: &super::domain::AvailableWitnessObservation,
) -> Result<(), super::domain::WitnessIssue> {
    let super::domain::RetainedWitnessState::Present(highest) = &input.retained else {
        return if value.consistency.predecessor.is_none() {
            Ok(())
        } else {
            Err(super::domain::WitnessIssue::FailedConsistency)
        };
    };
    if highest.subject.branch_id != input.subject.branch_id {
        return Err(super::domain::WitnessIssue::DomainSubstitution);
    }
    if highest.checkpoint.provider_id != value.checkpoint.provider_id {
        return Err(super::domain::WitnessIssue::ProviderSubstitution);
    }
    if input.subject.generation < highest.subject.generation || value.checkpoint.revision < highest.checkpoint.revision
    {
        return Err(super::domain::WitnessIssue::StaleCheckpoint);
    }
    if input.subject.generation == highest.subject.generation && input.subject != highest.subject {
        return Err(super::domain::WitnessIssue::Fork);
    }
    if value.checkpoint.revision == highest.checkpoint.revision
        && value.checkpoint.checkpoint_id != highest.checkpoint.checkpoint_id
    {
        return Err(super::domain::WitnessIssue::Fork);
    }
    if !highest.quorum.is_subset(&value.quorum.witnesses) {
        return Err(super::domain::WitnessIssue::InsufficientQuorum);
    }
    if value.consistency.predecessor.as_ref() != Some(&highest.checkpoint.checkpoint_id) {
        return Err(super::domain::WitnessIssue::FailedConsistency);
    }
    debug_assert!(input.subject.generation >= highest.subject.generation);
    debug_assert!(value.checkpoint.revision >= highest.checkpoint.revision);
    Ok(())
}

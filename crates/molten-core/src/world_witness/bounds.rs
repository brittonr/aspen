/// Reject unbounded collections before inspecting any of their members.
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
pub(super) fn validate(input: &super::domain::CurrentnessInput) -> Result<(), super::domain::WitnessIssue> {
    count(input.policy.allowed_witnesses.len())?;
    count(input.policy.minimum_quorum)?;
    retained_count(&input.retained)?;
    match input.observation.as_ref() {
        Some(super::domain::WitnessObservation::Available(value)) => count(value.quorum.witnesses.len())?,
        Some(super::domain::WitnessObservation::Fork { checkpoint_ids, .. }) => count(checkpoint_ids.len())?,
        Some(super::domain::WitnessObservation::Unavailable { .. }) | None => {}
    }
    label(&input.operation_id)?;
    contract(&input.policy.provider)?;
    labels(&input.policy.allowed_witnesses)?;
    retained(&input.retained)?;
    match input.observation.as_ref() {
        Some(super::domain::WitnessObservation::Available(value)) => available(value.as_ref())?,
        Some(super::domain::WitnessObservation::Fork {
            provider_id,
            checkpoint_ids,
        }) => {
            label(provider_id)?;
            labels(checkpoint_ids)?;
        }
        Some(super::domain::WitnessObservation::Unavailable { .. }) | None => {}
    }
    debug_assert!(input.policy.allowed_witnesses.len() <= super::domain::MAX_WITNESSES);
    debug_assert!(input.operation_id.len() <= super::domain::MAX_WITNESS_LABEL_BYTES);
    Ok(())
}

pub(super) fn validate_stage(staged: &super::planning::StagedClaim) -> Result<(), super::domain::WitnessIssue> {
    retained_count(&staged.retained)?;
    label(&staged.operation_id)?;
    label(&staged.transition.choregraph_after_identity)?;
    if let Some(before) = &staged.transition.choregraph_before_identity {
        label(before)?;
    }
    retained(&staged.retained)
}

fn count(value: usize) -> Result<(), super::domain::WitnessIssue> {
    if value > super::domain::MAX_WITNESSES {
        return Err(super::domain::WitnessIssue::BoundsExceeded);
    }
    Ok(())
}

fn label(value: &str) -> Result<(), super::domain::WitnessIssue> {
    if value.len() > super::domain::MAX_WITNESS_LABEL_BYTES {
        return Err(super::domain::WitnessIssue::BoundsExceeded);
    }
    Ok(())
}

fn labels(values: &alloc::collections::BTreeSet<String>) -> Result<(), super::domain::WitnessIssue> {
    for value in values {
        label(value)?;
    }
    Ok(())
}

fn contract(value: &super::domain::ProviderContract) -> Result<(), super::domain::WitnessIssue> {
    label(&value.provider_id)?;
    for field in [&value.contract_id, &value.source_revision, &value.license] {
        if field.len() > super::domain::MAX_WITNESS_CONTRACT_BYTES {
            return Err(super::domain::WitnessIssue::BoundsExceeded);
        }
    }
    Ok(())
}

fn checkpoint(value: &super::domain::SignedCheckpoint) -> Result<(), super::domain::WitnessIssue> {
    label(&value.provider_id)?;
    label(&value.checkpoint_id)
}

fn retained_count(value: &super::domain::RetainedWitnessState) -> Result<(), super::domain::WitnessIssue> {
    if let super::domain::RetainedWitnessState::Present(highest) = value {
        count(highest.quorum.len())?;
    }
    Ok(())
}

fn retained(value: &super::domain::RetainedWitnessState) -> Result<(), super::domain::WitnessIssue> {
    if let super::domain::RetainedWitnessState::Present(highest) = value {
        checkpoint(&highest.checkpoint)?;
        if let Some(predecessor) = &highest.consistency_predecessor {
            label(predecessor)?;
        }
        labels(&highest.quorum)?;
    }
    Ok(())
}

fn available(value: &super::domain::AvailableWitnessObservation) -> Result<(), super::domain::WitnessIssue> {
    contract(&value.contract)?;
    checkpoint(&value.checkpoint)?;
    label(&value.append.operation_id)?;
    label(&value.inclusion.checkpoint_id)?;
    label(&value.consistency.checkpoint_id)?;
    if let Some(predecessor) = &value.consistency.predecessor {
        label(predecessor)?;
    }
    label(&value.quorum.checkpoint_id)?;
    labels(&value.quorum.witnesses)?;
    label(&value.current_head.checkpoint_id)
}

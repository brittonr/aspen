/// The ChaosControl observation must match the machine descriptor and destination cohort and be
/// verified.
use super::*;

pub(super) fn verify_chaos_descriptor(
    chaos_observation: &super::super::ChaosControlDescriptorObservation,
    descriptor: &CheckpointDescriptor,
    destination: &CheckpointCohort,
) -> molten_node_host::error::Result<()> {
    let machine_descriptor = descriptor
        .components
        .iter()
        .find(|component| component.kind == CheckpointComponentKind::MachineDescriptor)
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("opaque machine descriptor is missing"))?;
    let is_target_match = chaos_observation.descriptor_ref == machine_descriptor.identity
        && chaos_observation.cohort_ref == destination.cohort_ref.as_str();
    let is_ready = chaos_observation.available && chaos_observation.identity_verified;
    if !is_target_match || !is_ready {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "ChaosControl descriptor observation is unavailable or drifted",
        ));
    }
    Ok(())
}

pub(super) fn validate_opaque_restore(
    restored: &[super::super::CheckpointStepObservation],
) -> molten_node_host::error::Result<()> {
    if restored.is_empty()
        || restored.len() > MAX_SNAPSHOT_COMPONENTS
        || restored.iter().any(|observation| observation.step != CheckpointRestoreStep::RestoreOpaqueMachine)
    {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "ChaosControl restore observations are empty, overbound, or use the wrong step",
        ));
    }
    for observation in restored {
        molten_preserves_shell::require_content_ref_field(
            &observation.observation_ref,
            molten_preserves_shell::FieldLabel("ChaosControl opaque restore observation"),
        )?;
    }
    Ok(())
}

pub(super) fn materialize_complete_inventory<M: SnapshotMaterializationPort>(
    descriptor: &CheckpointDescriptor,
    port: &mut M,
) -> molten_node_host::error::Result<
    std::collections::BTreeMap<CheckpointComponentKind, super::super::CheckpointMaterializationObservation>,
> {
    let mut components = descriptor.components.iter().collect::<Vec<_>>();
    components.sort_by_key(|component| component.kind);
    let mut observations = std::collections::BTreeMap::new();
    for component in components {
        let observation = port.observe_component(component)?;
        molten_preserves_shell::require_content_ref_field(
            &observation.observation_ref,
            molten_preserves_shell::FieldLabel("snapshot materialization observation"),
        )?;
        if observation.component_identity != component.identity
            || !observation.available
            || !observation.identity_verified
        {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "snapshot component materialization is unavailable or unverified",
            ));
        }
        if observations.insert(component.kind, observation).is_some() {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "snapshot component materialization was duplicated",
            ));
        }
    }
    debug_assert_eq!(observations.len(), descriptor.components.len());
    debug_assert!(observations.values().all(|item| item.available && item.identity_verified));
    Ok(observations)
}

pub(super) fn materialization_for(
    observations: &std::collections::BTreeMap<
        CheckpointComponentKind,
        super::super::CheckpointMaterializationObservation,
    >,
    kind: CheckpointComponentKind,
) -> molten_node_host::error::Result<&super::super::CheckpointMaterializationObservation> {
    observations.get(&kind).ok_or_else(|| {
        molten_node_host::error::Failure::invalid_harness("snapshot materialization observation is missing")
    })
}

pub(super) fn validate_admission(
    observation: &super::super::CheckpointAdmissionObservation,
    descriptor: &CheckpointDescriptor,
    destination: &CheckpointCohort,
    descriptor_ref: &str,
    minimum_generation: Option<u64>,
) -> molten_node_host::error::Result<()> {
    molten_preserves_shell::require_content_ref_field(
        &observation.admission_ref,
        molten_preserves_shell::FieldLabel("snapshot current-admission observation"),
    )?;
    let is_stale = minimum_generation.is_some_and(|minimum| observation.generation < minimum);
    let is_descriptor_match = observation.descriptor_ref == descriptor_ref
        && observation.profile_ref == descriptor.profile_ref.as_str()
        && observation.cohort_ref == destination.cohort_ref.as_str();
    if !observation.allowed || !is_descriptor_match || is_stale {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "snapshot current admission denied, drifted, or became stale",
        ));
    }
    Ok(())
}

pub(super) const fn component_for_step(step: CheckpointRestoreStep) -> Option<CheckpointComponentKind> {
    match step {
        CheckpointRestoreStep::RestoreDurableState => Some(CheckpointComponentKind::DurableState),
        CheckpointRestoreStep::RestoreHistory => Some(CheckpointComponentKind::History),
        CheckpointRestoreStep::RestoreTasks => Some(CheckpointComponentKind::Tasks),
        CheckpointRestoreStep::RestoreScheduler => Some(CheckpointComponentKind::Scheduler),
        CheckpointRestoreStep::RestoreTime => Some(CheckpointComponentKind::Time),
        CheckpointRestoreStep::RestoreEntropy => Some(CheckpointComponentKind::Entropy),
        CheckpointRestoreStep::RestoreEffects => Some(CheckpointComponentKind::Effects),
        CheckpointRestoreStep::VerifyClosure
        | CheckpointRestoreStep::VerifyCohort
        | CheckpointRestoreStep::MaterializeArtifacts
        | CheckpointRestoreStep::RestoreOpaqueMachine
        | CheckpointRestoreStep::RecreateHostHandles
        | CheckpointRestoreStep::RecheckCurrentAdmission
        | CheckpointRestoreStep::ActivateRuntime => None,
    }
}

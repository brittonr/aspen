use molten_core::world_snapshot::*;

use super::ChaosControlSnapshotDescriptorPort;
use super::CurrentSnapshotAdmissionPort;
use super::LogicalSnapshotRestorePort;
use super::OpaqueSnapshotRestorePort;
use super::SnapshotHostHandlePort;
use super::SnapshotMaterializationPort;
use super::SnapshotReceiptPort;

mod validation;
use self::validation::*;

pub struct LogicalCheckpointPorts<'a, M, A, H, R, P> {
    pub materialization: &'a mut M,
    pub admission: &'a mut A,
    pub handles: &'a mut H,
    pub runtime: &'a mut R,
    pub receipts: &'a mut P,
}

#[derive(Debug, Clone)]
pub struct LogicalCheckpointRestoreOutcome {
    pub descriptor: super::CanonicalCheckpointArtifact,
    pub compatibility: super::CanonicalCheckpointArtifact,
    pub plan: super::CanonicalCheckpointArtifact,
    pub receipt: super::CanonicalCheckpointArtifact,
    pub observations: Vec<super::CheckpointStepObservation>,
}

pub struct OpaqueCheckpointPorts<'a, M, C, A, H, R, P> {
    pub materialization: &'a mut M,
    pub chaoscontrol: &'a mut C,
    pub admission: &'a mut A,
    pub handles: &'a mut H,
    pub runtime: &'a mut R,
    pub receipts: &'a mut P,
}

#[derive(Debug, Clone)]
pub struct OpaqueCheckpointRestoreOutcome {
    pub descriptor: super::CanonicalCheckpointArtifact,
    pub compatibility: super::CanonicalCheckpointArtifact,
    pub plan: super::CanonicalCheckpointArtifact,
    pub receipt: super::CanonicalCheckpointArtifact,
    pub observations: Vec<super::CheckpointStepObservation>,
}

pub fn restore_logical_checkpoint<M, A, H, R, P>(
    descriptor: &CheckpointDescriptor,
    destination: &CheckpointCohort,
    ports: LogicalCheckpointPorts<'_, M, A, H, R, P>,
) -> molten_node_host::error::Result<LogicalCheckpointRestoreOutcome>
where
    M: SnapshotMaterializationPort,
    A: CurrentSnapshotAdmissionPort,
    H: SnapshotHostHandlePort,
    R: LogicalSnapshotRestorePort,
    P: SnapshotReceiptPort,
{
    if descriptor.class != CheckpointClass::Logical {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "logical snapshot restore rejects non-logical profiles",
        ));
    }
    let canonical_descriptor = super::canonical_checkpoint_descriptor(descriptor)?;
    let compatibility_report = validate_checkpoint(descriptor, destination);
    let canonical_compatibility = super::canonical_checkpoint_compatibility(&compatibility_report)?;
    let initial_admission =
        ports.admission.observe_current(descriptor, &canonical_descriptor.artifact_ref, destination)?;
    validate_admission(&initial_admission, descriptor, destination, &canonical_descriptor.artifact_ref, None)?;
    let restore_plan = plan_recover(descriptor, destination, CurrentAdmission::Admitted).map_err(|report| {
        molten_node_host::error::Failure::invalid_harness(format!("snapshot restore denied: {:?}", report.issues))
    })?;
    let canonical_plan = super::canonical_checkpoint_restore_plan(&restore_plan)?;
    let materializations = materialize_complete_inventory(descriptor, ports.materialization)?;
    let mut observations = Vec::with_capacity(restore_plan.steps.len());
    let mut final_admission = initial_admission;
    let descriptor_ref = &canonical_descriptor.artifact_ref;
    for step in &restore_plan.steps {
        let observation = match step {
            CheckpointRestoreStep::VerifyClosure => observed(*step, descriptor_ref.clone()),
            CheckpointRestoreStep::VerifyCohort => observed(*step, canonical_compatibility.artifact_ref.clone()),
            CheckpointRestoreStep::MaterializeArtifacts => {
                let observation = materialization_for(&materializations, CheckpointComponentKind::Artifact)?;
                observed(*step, observation.observation_ref.clone())
            }
            CheckpointRestoreStep::RecreateHostHandles => observed_content_ref(
                *step,
                ports.handles.recreate_handles(descriptor_ref)?,
                molten_preserves_shell::FieldLabel("host-handle recreation observation"),
            )?,
            CheckpointRestoreStep::RecheckCurrentAdmission => {
                let admission = ports.admission.observe_current(descriptor, descriptor_ref, destination)?;
                let prior_generation = Some(final_admission.generation);
                validate_admission(&admission, descriptor, destination, descriptor_ref, prior_generation)?;
                let observation = observed(*step, admission.admission_ref.clone());
                final_admission = admission;
                observation
            }
            CheckpointRestoreStep::ActivateRuntime => observed_content_ref(
                *step,
                ports.runtime.activate(descriptor_ref)?,
                molten_preserves_shell::FieldLabel("snapshot activation observation"),
            )?,
            CheckpointRestoreStep::RestoreOpaqueMachine => {
                return Err(molten_node_host::error::Failure::invalid_harness(
                    "logical snapshot plan contains an opaque restore step",
                ));
            }
            state_step => restore_state_component(ports.runtime, descriptor, &materializations, *state_step)?,
        };
        observations.push(observation);
    }

    let canonical_receipt = publish_restored_receipt(ports.receipts, RestoredReceiptRefs {
        descriptor_ref: &canonical_descriptor.artifact_ref,
        compatibility_ref: &canonical_compatibility.artifact_ref,
        restore_plan_ref: &canonical_plan.artifact_ref,
        current_admission_ref: final_admission.admission_ref,
    })?;
    debug_assert_eq!(descriptor.class, CheckpointClass::Logical);
    debug_assert_eq!(observations.len(), restore_plan.steps.len());
    Ok(LogicalCheckpointRestoreOutcome {
        descriptor: canonical_descriptor,
        compatibility: canonical_compatibility,
        plan: canonical_plan,
        receipt: canonical_receipt,
        observations,
    })
}

/// Restores one exact opaque snapshot through the admitted ChaosControl profile.
///
/// # Errors
///
/// Returns a bounded error for descriptor drift, unavailable components, stale
/// admission, wrong restore observations, handle failure, or activation failure.
// r[impl molten.world_snapshot.opaque]
// r[impl molten.world_snapshot.restore]
pub fn restore_opaque_checkpoint<M, C, A, H, R, P>(
    descriptor: &CheckpointDescriptor,
    destination: &CheckpointCohort,
    ports: OpaqueCheckpointPorts<'_, M, C, A, H, R, P>,
) -> molten_node_host::error::Result<OpaqueCheckpointRestoreOutcome>
where
    M: SnapshotMaterializationPort,
    C: ChaosControlSnapshotDescriptorPort,
    A: CurrentSnapshotAdmissionPort,
    H: SnapshotHostHandlePort,
    R: OpaqueSnapshotRestorePort,
    P: SnapshotReceiptPort,
{
    if descriptor.class != CheckpointClass::Opaque {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "opaque snapshot restore rejects non-opaque profiles",
        ));
    }
    let canonical_descriptor = super::canonical_checkpoint_descriptor(descriptor)?;
    let compatibility_report = validate_checkpoint(descriptor, destination);
    let canonical_compatibility = super::canonical_checkpoint_compatibility(&compatibility_report)?;
    if compatibility_report.verdict != CompatibilityVerdict::Compatible {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "opaque snapshot restore denied: {:?}",
            compatibility_report.issues
        )));
    }
    let chaos_observation = ports.chaoscontrol.observe_descriptor(descriptor)?;
    verify_chaos_descriptor(&chaos_observation, descriptor, destination)?;
    let desc_ref = &canonical_descriptor.artifact_ref;
    let initial_admission = ports.admission.observe_current(descriptor, desc_ref, destination)?;
    validate_admission(&initial_admission, descriptor, destination, desc_ref, None)?;
    let restore_plan = plan_recover(descriptor, destination, CurrentAdmission::Admitted).map_err(|r| {
        molten_node_host::error::Failure::invalid_harness(format!("opaque snapshot restore denied: {:?}", r.issues))
    })?;
    let canonical_plan = super::canonical_checkpoint_restore_plan(&restore_plan)?;
    let materializations = materialize_complete_inventory(descriptor, ports.materialization)?;
    let artifact_ref =
        materialization_for(&materializations, CheckpointComponentKind::Artifact)?.observation_ref.clone();
    let mut observations = vec![
        observed(CheckpointRestoreStep::VerifyClosure, desc_ref.clone()),
        observed(CheckpointRestoreStep::VerifyCohort, canonical_compatibility.artifact_ref.clone()),
        observed(CheckpointRestoreStep::MaterializeArtifacts, artifact_ref),
    ];
    let restored = ports.runtime.restore_exact(descriptor, destination)?;
    validate_opaque_restore(&restored)?;
    observations.extend(restored);
    let label = molten_preserves_shell::FieldLabel;
    let handle_obs = ports.handles.recreate_handles(desc_ref)?;
    observations.push(observed_content_ref(
        CheckpointRestoreStep::RecreateHostHandles,
        handle_obs,
        label("opaque host-handle recreation observation"),
    )?);
    let final_admission = ports.admission.observe_current(descriptor, desc_ref, destination)?;
    validate_admission(&final_admission, descriptor, destination, desc_ref, Some(initial_admission.generation))?;
    observations.push(observed(CheckpointRestoreStep::RecheckCurrentAdmission, final_admission.admission_ref.clone()));
    let active_obs = ports.runtime.activate(desc_ref)?;
    observations.push(observed_content_ref(
        CheckpointRestoreStep::ActivateRuntime,
        active_obs,
        label("opaque snapshot activation observation"),
    )?);
    let canonical_receipt = publish_restored_receipt(ports.receipts, RestoredReceiptRefs {
        descriptor_ref: desc_ref,
        compatibility_ref: &canonical_compatibility.artifact_ref,
        restore_plan_ref: &canonical_plan.artifact_ref,
        current_admission_ref: final_admission.admission_ref,
    })?;
    debug_assert_eq!(descriptor.class, CheckpointClass::Opaque);
    debug_assert!(!observations.is_empty());
    Ok(OpaqueCheckpointRestoreOutcome {
        descriptor: canonical_descriptor,
        compatibility: canonical_compatibility,
        plan: canonical_plan,
        receipt: canonical_receipt,
        observations,
    })
}

const fn observed(step: CheckpointRestoreStep, observation_ref: String) -> super::CheckpointStepObservation {
    super::CheckpointStepObservation { step, observation_ref }
}

fn observed_content_ref(
    step: CheckpointRestoreStep,
    observation_ref: String,
    label: molten_preserves_shell::FieldLabel,
) -> molten_node_host::error::Result<super::CheckpointStepObservation> {
    molten_preserves_shell::require_content_ref_field(&observation_ref, label)?;
    Ok(observed(step, observation_ref))
}

struct RestoredReceiptRefs<'a> {
    descriptor_ref: &'a str,
    compatibility_ref: &'a str,
    restore_plan_ref: &'a str,
    current_admission_ref: String,
}

fn publish_restored_receipt<P: SnapshotReceiptPort>(
    receipts: &mut P,
    refs: RestoredReceiptRefs<'_>,
) -> molten_node_host::error::Result<super::CanonicalCheckpointArtifact> {
    let canonical_receipt = super::canonical_checkpoint_receipt(&restored_receipt(refs))?;
    receipts.publish_receipt(&canonical_receipt.artifact_ref, &canonical_receipt.bytes)?;
    Ok(canonical_receipt)
}

fn restored_receipt(refs: RestoredReceiptRefs<'_>) -> CheckpointReceipt {
    CheckpointReceipt {
        decision: CheckpointReceiptDecision::Restored,
        descriptor_ref: refs.descriptor_ref.to_string(),
        compatibility_ref: refs.compatibility_ref.to_string(),
        restore_plan_ref: Some(refs.restore_plan_ref.to_string()),
        clone_plan_ref: None,
        current_admission_ref: Some(refs.current_admission_ref),
        issues: Vec::new(),
        non_claims: SNAPSHOT_NON_CLAIMS.iter().map(ToString::to_string).collect(),
    }
}

/// Restores one logical state component from its materialization and requires an observation for
/// that step.
fn restore_state_component<R: LogicalSnapshotRestorePort>(
    runtime: &mut R,
    descriptor: &CheckpointDescriptor,
    materializations: &std::collections::BTreeMap<CheckpointComponentKind, super::CheckpointMaterializationObservation>,
    state_step: CheckpointRestoreStep,
) -> molten_node_host::error::Result<super::CheckpointStepObservation> {
    let kind = component_for_step(state_step).ok_or_else(|| {
        molten_node_host::error::Failure::invalid_harness("logical snapshot plan contains an unmapped restore step")
    })?;
    let component =
        descriptor.components.iter().find(|component| component.kind == kind).ok_or_else(|| {
            molten_node_host::error::Failure::invalid_harness("logical snapshot component disappeared")
        })?;
    let materialization = materialization_for(materializations, kind)?;
    let observation = runtime.restore_component(state_step, component, materialization)?;
    if observation.step != state_step {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "logical snapshot adapter returned an observation for the wrong step",
        ));
    }
    molten_preserves_shell::require_content_ref_field(
        &observation.observation_ref,
        molten_preserves_shell::FieldLabel("logical restore observation"),
    )?;
    debug_assert_eq!(observation.step, state_step);
    debug_assert_eq!(component.kind, kind);
    Ok(observation)
}

use molten_core::world_replay::*;

use super::super::*;

pub(super) fn validate_initial_profile(
    profile: &PlaybackProfile,
    initial_commit: &molten_world_commit_merge::world_commit::CanonicalRevision,
) -> molten_node_host::error::Result<()> {
    let expected_kind = match profile.kind {
        PlaybackProfileKind::Logical => molten_core::world_commit::SnapshotProfileKind::Logical,
        PlaybackProfileKind::Opaque => molten_core::world_commit::SnapshotProfileKind::Opaque,
    };
    if initial_commit.core.profile.kind != expected_kind
        || initial_commit.core.profile.profile_ref != profile.profile_ref
        || initial_commit.core.profile.cohort_ref != profile.cohort_ref
    {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world replay initial commit profile does not match the replay profile",
        ));
    }
    Ok(())
}

pub(super) fn validate_materialization(
    member: &PlaybackPodMember,
    observation: &PlaybackMaterializationObservation,
) -> molten_node_host::error::Result<()> {
    molten_preserves_shell::require_content_ref_field(
        &observation.observation_ref,
        molten_preserves_shell::FieldLabel("world replay materialization"),
    )?;
    if observation.object_ref != member.object_ref || !observation.available || !observation.identity_verified {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world replay member materialization is unavailable or unverified",
        ));
    }
    Ok(())
}

pub(super) fn validate_restore(
    profile: &PlaybackProfile,
    observation: &PlaybackRestoreObservation,
) -> molten_node_host::error::Result<()> {
    molten_preserves_shell::require_content_ref_field(
        &observation.observation_ref,
        molten_preserves_shell::FieldLabel("world replay restore"),
    )?;
    if observation.profile_ref != profile.profile_ref.as_str() {
        return Err(molten_node_host::error::Failure::invalid_harness("world replay restore profile drifted"));
    }
    let expected_cohort = profile.cohort_ref.as_ref().map(molten_core::world_commit::SnapshotCohortRef::as_str);
    if observation.cohort_ref.as_deref() != expected_cohort {
        return Err(molten_node_host::error::Failure::invalid_harness("world replay restore cohort drifted"));
    }
    if profile.kind == PlaybackProfileKind::Opaque && observation.logical_fallback_used {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "opaque world replay attempted a logical fallback",
        ));
    }
    Ok(())
}

pub(super) fn validate_admission_binding(
    trace: &PlaybackTransitionTrail,
    capsule: &PlaybackPod,
    observation: &PlaybackAdmissionObservation,
) -> molten_node_host::error::Result<()> {
    molten_preserves_shell::require_content_ref_field(
        &observation.observation_ref,
        molten_preserves_shell::FieldLabel("world replay current admission"),
    )?;
    if observation.trace_ref != trace.trace_ref
        || observation.capsule_ref != capsule.capsule_ref
        || observation.profile_ref != trace.profile.profile_ref.as_str()
    {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world replay current admission is bound to different inputs",
        ));
    }
    Ok(())
}

pub(super) fn validate_execution(
    step: &PlaybackTransitionStep,
    observation: &PlaybackExecutionObservation,
) -> molten_node_host::error::Result<()> {
    molten_preserves_shell::require_content_ref_field(
        &observation.observation_ref,
        molten_preserves_shell::FieldLabel("world replay transition execution"),
    )?;
    if observation.position != step.position || observation.input_ref != step.input.input_ref {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world replay transition execution is bound to the wrong step",
        ));
    }
    Ok(())
}

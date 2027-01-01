pub(super) fn project_plan(
    descriptor: &molten_core::world_snapshot::CheckpointDescriptor,
    request: &molten_core::world_snapshot::ClonePlanRequest,
    plan: &vm_cohort_core::CohortPlan,
) -> molten_node_host::error::Result<super::cohort::VmCohortPlanProjection> {
    if request.children.len() != plan.clones.len() {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "VM Cohort clone count differs from Molten child count",
        ));
    }
    let mechanism_plan_json = serde_json::to_vec(plan).map_err(|error| {
        molten_node_host::error::Failure::invalid_harness(format!("VM Cohort plan serialization failed: {error}"))
    })?;
    let plan_ref = canonical_ref("mechanism-plan", &super::plan::cohort_plan_value(plan))?;
    let mut clones = Vec::with_capacity(plan.clones.len());
    for (index, (child, clone)) in request.children.iter().zip(&plan.clones).enumerate() {
        clones.push(clone_binding(index, child, clone)?);
    }
    Ok(super::cohort::VmCohortPlanProjection {
        plan_ref,
        descriptor_ref: component_ref(
            descriptor,
            molten_core::world_snapshot::CheckpointComponentKind::MachineDescriptor,
        )?
        .to_string(),
        cohort_ref: plan.cohort_ref.as_str().to_string(),
        checkpoint_ref: plan.checkpoint_ref.as_str().to_string(),
        policy_ref: plan.policy_ref.as_str().to_string(),
        worker_count: plan.reservation.workers,
        mechanism_plan_json,
        clones,
        fault_authority_granted: false,
        replay_authority_granted: false,
        release_authority_granted: false,
    })
}

fn clone_binding(
    index: usize,
    child: &molten_core::world_snapshot::CloneChild,
    clone: &vm_cohort_core::ClonePlan,
) -> molten_node_host::error::Result<super::cohort::VmCohortCloneBinding> {
    let child_index = u32::try_from(index)
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("VM Cohort child index exceeds u32"))?;
    Ok(super::cohort::VmCohortCloneBinding {
        child_index,
        vm_clone_ref: clone.clone_ref.as_str().to_string(),
        memory_overlay: child.memory_overlay.0.clone(),
        device_overlay: child.device_overlay.0.clone(),
        disk_overlay: child.disk_overlay.0.clone(),
        endpoint_overlay: child.endpoint_overlay.0.clone(),
        vm_surface_refs: clone.surfaces.iter().map(|surface| surface.resource_ref.as_str().to_string()).collect(),
    })
}

pub(super) fn validate_mapped_descriptor(
    descriptor: &molten_core::world_snapshot::CheckpointDescriptor,
    envelope: &chaoscontrol_snapshot_descriptor::SnapshotDescriptorEnvelope,
) -> molten_node_host::error::Result<()> {
    chaoscontrol_snapshot_descriptor::validate_descriptor(&envelope.descriptor).map_err(|error| {
        molten_node_host::error::Failure::invalid_harness(format!("ChaosControl descriptor denied: {error:?}"))
    })?;
    let observed = chaoscontrol_snapshot_descriptor::descriptor_identity(&envelope.descriptor).map_err(|error| {
        molten_node_host::error::Failure::invalid_harness(format!("ChaosControl identity failed: {error:?}"))
    })?;
    if observed != envelope.descriptor_id
        || component_ref(descriptor, molten_core::world_snapshot::CheckpointComponentKind::MachineDescriptor)?
            != tagged_ref(&observed)?
    {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "VM Cohort ChaosControl descriptor binding drifted",
        ));
    }
    Ok(())
}

pub(super) fn validate_limits(limits: &super::cohort::VmCohortLimits) -> molten_node_host::error::Result<()> {
    let adapter = adapter_ref();
    for value in [limits.policy_ref.as_str(), adapter.as_str()] {
        molten_preserves_shell::validate_content_ref(value)
            .map_err(|_| molten_node_host::error::Failure::invalid_harness("VM Cohort policy reference is invalid"))?;
    }
    Ok(())
}

pub(super) fn mechanism_limits(
    limits: &super::cohort::VmCohortLimits,
) -> molten_node_host::error::Result<vm_cohort_core::ResourceLimits> {
    Ok(vm_cohort_core::ResourceLimits {
        policy_ref: vm_profile_ref(&limits.policy_ref)?,
        maximum: vm_cohort_core::ResourceVector {
            workers: limits.maximum_workers,
            vcpus: limits.maximum_vcpus,
            memory_bytes: limits.maximum_memory_bytes,
            storage_bytes: limits.maximum_storage_bytes,
            mappings: limits.maximum_mappings,
            endpoints: limits.maximum_endpoints,
            in_flight: limits.maximum_in_flight,
        },
        max_attempts: limits.max_attempts,
        retry_delay_ticks: limits.retry_delay_ticks,
        max_retry_delay_ticks: limits.max_retry_delay_ticks,
        memory_page_bytes: limits.memory_page_bytes,
        disk_page_bytes: limits.disk_page_bytes,
    })
}

pub(super) fn component_ref(
    descriptor: &molten_core::world_snapshot::CheckpointDescriptor,
    kind: molten_core::world_snapshot::CheckpointComponentKind,
) -> molten_node_host::error::Result<&str> {
    descriptor
        .components
        .iter()
        .find(|component| component.kind == kind)
        .map(|component| component.identity.as_str())
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("VM Cohort descriptor component is missing"))
}

pub(super) fn fact_ref(
    descriptor: &molten_core::world_snapshot::CheckpointDescriptor,
    kind: molten_core::world_snapshot::CohortFactKind,
) -> molten_node_host::error::Result<&str> {
    descriptor
        .cohort
        .facts
        .iter()
        .find(|fact| fact.kind == kind)
        .map(|fact| fact.identity.as_str())
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("VM Cohort cohort fact is missing"))
}

pub(super) fn guest_artifact_ref(
    descriptor: &chaoscontrol_snapshot_descriptor::SnapshotDescriptor,
    role: chaoscontrol_snapshot_descriptor::GuestArtifactRole,
) -> molten_node_host::error::Result<String> {
    let artifact =
        descriptor.guest_artifacts.iter().find(|artifact| artifact.role == role).ok_or_else(|| {
            molten_node_host::error::Failure::invalid_harness("ChaosControl guest artifact is missing")
        })?;
    canonical_ref("guest-artifact", &super::super::chaoscontrol::projection::guest_artifact_value(artifact))
}

pub(super) fn guest_image_ref(
    descriptor: &chaoscontrol_snapshot_descriptor::SnapshotDescriptor,
) -> molten_node_host::error::Result<String> {
    canonical_ref(
        "guest-image",
        &super::super::chaoscontrol::projection::guest_artifacts_value(&descriptor.guest_artifacts),
    )
}

pub(super) fn context_ref(
    descriptor: &molten_core::world_snapshot::CheckpointDescriptor,
    request: &molten_core::world_snapshot::ClonePlanRequest,
) -> molten_node_host::error::Result<String> {
    let mut hasher = blake3::Hasher::new_derive_key(super::cohort::VM_COHORT_CONTEXT_DOMAIN);
    update_text(&mut hasher, descriptor.commit_ref.as_str())?;
    update_text(&mut hasher, descriptor.cohort.cohort_ref.as_str())?;
    for child in &request.children {
        update_text(&mut hasher, &child.memory_overlay.0)?;
        update_text(&mut hasher, &child.device_overlay.0)?;
        update_text(&mut hasher, &child.disk_overlay.0)?;
        update_text(&mut hasher, &child.endpoint_overlay.0)?;
    }
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}

pub(super) fn adapter_ref() -> String {
    let mut hasher = blake3::Hasher::new_derive_key(super::cohort::VM_COHORT_ADAPTER_DOMAIN);
    hasher.update(super::cohort::VM_COHORT_PUBLICATION_REVISION.as_bytes());
    format!("blake3:{}", hasher.finalize().to_hex())
}

/// BLAKE3 over the plan domain, the label, and the canonical packed bytes of an explicit Preserves
/// projection of a VM Cohort or ChaosControl DTO. The JSON mechanism handoff bytes are payload only
/// and never identity material.
// r[impl molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
pub(super) fn canonical_ref(label: &str, value: &preserves::IOValue) -> molten_node_host::error::Result<String> {
    let bytes = molten_preserves_shell::canonical_bytes(value).map_err(|error| {
        molten_node_host::error::Failure::invalid_harness(format!("VM Cohort identity projection failed: {error}"))
    })?;
    let mut hasher = blake3::Hasher::new_derive_key(super::cohort::VM_COHORT_PLAN_DOMAIN);
    update_text(&mut hasher, label)?;
    update_bytes(&mut hasher, &bytes)?;
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}

fn tagged_ref(identity: &chaoscontrol_snapshot_descriptor::TaggedDigest) -> molten_node_host::error::Result<String> {
    if identity.algorithm != chaoscontrol_snapshot_descriptor::DigestAlgorithm::Blake3 {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "ChaosControl descriptor identity is not BLAKE3",
        ));
    }
    Ok(format!("blake3:{}", identity.hex))
}

pub(super) fn vm_resource_ref(value: &str) -> molten_node_host::error::Result<vm_cohort_core::ResourceRef> {
    vm_cohort_core::ResourceRef::new(value.to_string())
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("VM Cohort resource reference is invalid"))
}

pub(super) fn vm_profile_ref(value: &str) -> molten_node_host::error::Result<vm_cohort_core::SpecRef> {
    vm_cohort_core::SpecRef::new(value.to_string())
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("VM Cohort profile reference is invalid"))
}

pub(super) fn clone_issues(
    issues: Vec<molten_core::world_snapshot::CheckpointIssue>,
) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("Molten clone plan denied: {issues:?}"))
}

fn update_text(hasher: &mut blake3::Hasher, value: &str) -> molten_node_host::error::Result<()> {
    update_bytes(hasher, value.as_bytes())
}

fn update_bytes(hasher: &mut blake3::Hasher, value: &[u8]) -> molten_node_host::error::Result<()> {
    let length = u64::try_from(value.len())
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("VM Cohort identity input exceeds u64"))?;
    hasher.update(&length.to_le_bytes());
    hasher.update(value);
    Ok(())
}

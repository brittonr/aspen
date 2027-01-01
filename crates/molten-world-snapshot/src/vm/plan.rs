//! Explicit Preserves identity projection of a VM Cohort plan.

/// The identity projection of a VM Cohort plan. Every struct is destructured exhaustively (no `..`)
/// and every enum is matched without a wildcard, so an upstream field or variant change fails to
/// compile here instead of silently entering or escaping the plan identity. Clones and effects keep
/// their planned order.
pub(super) fn cohort_plan_value(plan: &vm_cohort_core::CohortPlan) -> preserves::IOValue {
    let vm_cohort_core::CohortPlan {
        cohort_ref,
        checkpoint_ref,
        policy_ref,
        reservation,
        clones,
        effects,
    } = plan;
    let reservation = resource_vector_value(reservation);
    let clones = clones.iter().map(clone_plan_value).collect();
    let effects = effects.iter().map(effect_request_value).collect();
    molten_preserves_shell::record("cohort-plan", vec![
        molten_preserves_shell::string(cohort_ref.as_str()),
        molten_preserves_shell::string(checkpoint_ref.as_str()),
        molten_preserves_shell::string(policy_ref.as_str()),
        reservation,
        molten_preserves_shell::sequence(clones),
        molten_preserves_shell::sequence(effects),
    ])
}

fn resource_vector_value(reservation: &vm_cohort_core::ResourceVector) -> preserves::IOValue {
    let vm_cohort_core::ResourceVector {
        workers,
        vcpus,
        memory_bytes,
        storage_bytes,
        mappings,
        endpoints,
        in_flight,
    } = reservation;
    molten_preserves_shell::record("resource-vector", vec![
        molten_preserves_shell::u64_value(u64::from(*workers)),
        molten_preserves_shell::u64_value(u64::from(*vcpus)),
        molten_preserves_shell::u64_value(*memory_bytes),
        molten_preserves_shell::u64_value(*storage_bytes),
        molten_preserves_shell::u64_value(u64::from(*mappings)),
        molten_preserves_shell::u64_value(u64::from(*endpoints)),
        molten_preserves_shell::u64_value(u64::from(*in_flight)),
    ])
}

fn clone_plan_value(clone: &vm_cohort_core::ClonePlan) -> preserves::IOValue {
    let vm_cohort_core::ClonePlan {
        clone_ref,
        memory_base_ref,
        disk_base_ref,
        surfaces,
    } = clone;
    let surfaces = surfaces.iter().map(surface_plan_value).collect();
    molten_preserves_shell::record("clone-plan", vec![
        molten_preserves_shell::string(clone_ref.as_str()),
        molten_preserves_shell::string(memory_base_ref.as_str()),
        molten_preserves_shell::string(disk_base_ref.as_str()),
        molten_preserves_shell::sequence(surfaces),
    ])
}

fn surface_plan_value(surface: &vm_cohort_core::SurfacePlan) -> preserves::IOValue {
    let vm_cohort_core::SurfacePlan { kind, resource_ref } = surface;
    let kind = match kind {
        vm_cohort_core::MutableSurfaceKind::Memory => "memory",
        vm_cohort_core::MutableSurfaceKind::Disk => "disk",
        vm_cohort_core::MutableSurfaceKind::Device => "device",
        vm_cohort_core::MutableSurfaceKind::Endpoint => "endpoint",
        vm_cohort_core::MutableSurfaceKind::Output => "output",
        vm_cohort_core::MutableSurfaceKind::Lifecycle => "lifecycle",
    };
    molten_preserves_shell::record("surface-plan", vec![
        molten_preserves_shell::string(kind),
        molten_preserves_shell::string(resource_ref.as_str()),
    ])
}

fn effect_request_value(effect: &vm_cohort_core::EffectRequest) -> preserves::IOValue {
    let vm_cohort_core::EffectRequest {
        operation_ref,
        clone_ref,
        kind,
    } = effect;
    let kind = match kind {
        vm_cohort_core::EffectKind::PrepareMemory => "prepare-memory",
        vm_cohort_core::EffectKind::PrepareDisk => "prepare-disk",
        vm_cohort_core::EffectKind::RestoreVcpu => "restore-vcpu",
        vm_cohort_core::EffectKind::RestoreDevice => "restore-device",
        vm_cohort_core::EffectKind::BindEndpoint => "bind-endpoint",
        vm_cohort_core::EffectKind::Activate => "activate",
    };
    molten_preserves_shell::record("effect-request", vec![
        molten_preserves_shell::string(operation_ref.as_str()),
        molten_preserves_shell::string(clone_ref.as_str()),
        molten_preserves_shell::string(kind),
    ])
}

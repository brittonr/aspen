//! Explicit Preserves identity projection of a VM Cohort plan.

use molten_preserves_shell::record;
use molten_preserves_shell::sequence;
use molten_preserves_shell::string;
use molten_preserves_shell::u64_value;
use preserves::IOValue;

/// The identity projection of a VM Cohort plan. Every struct is destructured exhaustively (no `..`)
/// and every enum is matched without a wildcard, so an upstream field or variant change fails to
/// compile here instead of silently entering or escaping the plan identity. Clones and effects keep
/// their planned order.
pub(super) fn cohort_plan_value(plan: &vm_cohort_core::CohortPlan) -> IOValue {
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
    record("cohort-plan", vec![
        string(cohort_ref.as_str()),
        string(checkpoint_ref.as_str()),
        string(policy_ref.as_str()),
        reservation,
        sequence(clones),
        sequence(effects),
    ])
}

fn resource_vector_value(reservation: &vm_cohort_core::ResourceVector) -> IOValue {
    let vm_cohort_core::ResourceVector {
        workers,
        vcpus,
        memory_bytes,
        storage_bytes,
        mappings,
        endpoints,
        in_flight,
    } = reservation;
    record("resource-vector", vec![
        u64_value(u64::from(*workers)),
        u64_value(u64::from(*vcpus)),
        u64_value(*memory_bytes),
        u64_value(*storage_bytes),
        u64_value(u64::from(*mappings)),
        u64_value(u64::from(*endpoints)),
        u64_value(u64::from(*in_flight)),
    ])
}

fn clone_plan_value(clone: &vm_cohort_core::ClonePlan) -> IOValue {
    let vm_cohort_core::ClonePlan {
        clone_ref,
        memory_base_ref,
        disk_base_ref,
        surfaces,
    } = clone;
    let surfaces = surfaces.iter().map(surface_plan_value).collect();
    record("clone-plan", vec![
        string(clone_ref.as_str()),
        string(memory_base_ref.as_str()),
        string(disk_base_ref.as_str()),
        sequence(surfaces),
    ])
}

fn surface_plan_value(surface: &vm_cohort_core::SurfacePlan) -> IOValue {
    let vm_cohort_core::SurfacePlan { kind, resource_ref } = surface;
    let kind = match kind {
        vm_cohort_core::MutableSurfaceKind::Memory => "memory",
        vm_cohort_core::MutableSurfaceKind::Disk => "disk",
        vm_cohort_core::MutableSurfaceKind::Device => "device",
        vm_cohort_core::MutableSurfaceKind::Endpoint => "endpoint",
        vm_cohort_core::MutableSurfaceKind::Output => "output",
        vm_cohort_core::MutableSurfaceKind::Lifecycle => "lifecycle",
    };
    record("surface-plan", vec![string(kind), string(resource_ref.as_str())])
}

fn effect_request_value(effect: &vm_cohort_core::EffectRequest) -> IOValue {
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
    record("effect-request", vec![string(operation_ref.as_str()), string(clone_ref.as_str()), string(kind)])
}

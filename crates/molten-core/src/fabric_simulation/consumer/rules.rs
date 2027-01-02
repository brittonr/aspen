use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn validate_shape(
    input: &InstalledWorldInput,
    registry: &[InstalledExtensionProfile],
) -> Result<(), InstalledWorldIssue> {
    if registry.is_empty() || registry.len() > MAX_INSTALLED_SIMULATION_ITEMS {
        return Err(InstalledWorldIssue::Bound);
    }
    if input.nodes.is_empty() || input.nodes.len() > MAX_INSTALLED_SIMULATION_ITEMS {
        return Err(InstalledWorldIssue::Bound);
    }
    if input.workload.is_empty()
        || input.workload.len() as u64 > input.mechanisms.bounds.max_choices
        || input.invariants.len() > MAX_INSTALLED_SIMULATION_ITEMS
    {
        return Err(InstalledWorldIssue::Bound);
    }
    if !input.mechanisms.workload.is_empty() {
        return Err(InstalledWorldIssue::ReferenceWorkload);
    }
    if input
        .mechanisms
        .invariants
        .iter()
        .any(|invariant| matches!(invariant, SimulationInvariant::ExtensionSemantic { .. }))
    {
        return Err(InstalledWorldIssue::ReferenceInvariant);
    }
    debug_assert!(!registry.is_empty() && !input.nodes.is_empty());
    debug_assert!(!input.workload.is_empty() && input.mechanisms.workload.is_empty());
    Ok(())
}
pub(super) fn profile_registry(
    registry: &[InstalledExtensionProfile],
) -> Result<alloc::collections::BTreeMap<crate::nominal::ArtifactRef, &InstalledExtensionProfile>, InstalledWorldIssue>
{
    let mut profiles = alloc::collections::BTreeMap::new();
    for profile in registry {
        if profile.service_generation == 0
            || profile.max_nodes == 0
            || profile.max_nodes > MAX_INSTALLED_SIMULATION_ITEMS as u64
        {
            return Err(InstalledWorldIssue::InvalidProfile);
        }
        if profile.max_steps == 0 || profile.max_steps > 4096 {
            return Err(InstalledWorldIssue::InvalidProfile);
        }
        if profile.required_invariants.is_empty() || profile.required_invariants.len() > MAX_INSTALLED_SIMULATION_ITEMS
        {
            return Err(InstalledWorldIssue::InvalidProfile);
        }
        if [
            &profile.core.implementation_ref,
            &profile.core.manifest_ref,
            &profile.core.callback_dispatcher_ref,
            &profile.core.protocol_core_ref,
            &profile.core.state_machine_ref,
            &profile.core.schema_set_ref,
            &profile.core.port_contract_set_ref,
        ]
        .into_iter()
        .any(|reference| !crate::fabric::valid_blake3_ref(reference))
        {
            return Err(InstalledWorldIssue::InvalidProfile);
        }
        let unique: alloc::collections::BTreeSet<_> =
            profile.required_invariants.iter().map(|row| &row.invariant_ref).collect();
        if unique.len() != profile.required_invariants.len() {
            return Err(InstalledWorldIssue::DuplicateInvariant);
        }
        if profiles.insert(profile.profile_ref.clone(), profile).is_some() {
            return Err(InstalledWorldIssue::DuplicateProfile);
        }
    }
    debug_assert_eq!(profiles.len(), registry.len());
    debug_assert!(profiles.values().all(|profile| profile.service_generation > 0));
    Ok(profiles)
}
pub(super) fn validate_nodes(
    input: &InstalledWorldInput,
    registry: &alloc::collections::BTreeMap<crate::nominal::ArtifactRef, &InstalledExtensionProfile>,
) -> Result<alloc::collections::BTreeSet<crate::nominal::ArtifactRef>, InstalledWorldIssue> {
    if input.nodes.len() != input.mechanisms.nodes.len() {
        return Err(InstalledWorldIssue::MissingNode);
    }
    let mut nodes = alloc::collections::BTreeSet::new();
    let mut selected = alloc::collections::BTreeSet::new();
    for binding in &input.nodes {
        if !nodes.insert(&binding.node_id) {
            return Err(InstalledWorldIssue::DuplicateNode);
        }
        let node = input
            .mechanisms
            .nodes
            .iter()
            .find(|node| node.node_id == binding.node_id)
            .ok_or(InstalledWorldIssue::MissingNode)?;
        let profile = registry.get(&binding.profile_ref).ok_or(InstalledWorldIssue::UnknownProfile)?;
        if node.extension_id != profile.extension_id.as_str() {
            return Err(InstalledWorldIssue::WrongExtension);
        }
        if node.generation != profile.service_generation {
            return Err(InstalledWorldIssue::WorkloadGeneration);
        }
        if node.same_core.live != profile.core || node.same_core.simulation != profile.core {
            return Err(InstalledWorldIssue::WrongCore);
        }
        selected.insert(binding.profile_ref.clone());
    }
    for reference in &selected {
        let count = input.nodes.iter().filter(|binding| &binding.profile_ref == reference).count();
        if count as u64 > registry[reference].max_nodes {
            return Err(InstalledWorldIssue::Bound);
        }
    }
    debug_assert_eq!(nodes.len(), input.nodes.len());
    debug_assert!(!selected.is_empty());
    Ok(selected)
}
pub(super) fn validate_workload(
    input: &InstalledWorldInput,
    registry: &alloc::collections::BTreeMap<crate::nominal::ArtifactRef, &InstalledExtensionProfile>,
    selected: &alloc::collections::BTreeSet<crate::nominal::ArtifactRef>,
) -> Result<(), InstalledWorldIssue> {
    let mut sequences: Vec<_> = input.workload.iter().collect();
    sequences.sort_by_key(|step| step.sequence);
    for (sequence, step) in sequences.into_iter().enumerate() {
        if step.sequence != sequence as u64 {
            return Err(InstalledWorldIssue::WorkloadSequence);
        }
        let binding = input
            .nodes
            .iter()
            .find(|binding| binding.node_id == step.node_id)
            .ok_or(InstalledWorldIssue::MissingNode)?;
        if binding.profile_ref != step.profile_ref {
            return Err(InstalledWorldIssue::UnknownProfile);
        }
        let node = input
            .mechanisms
            .nodes
            .iter()
            .find(|node| node.node_id == step.node_id)
            .ok_or(InstalledWorldIssue::MissingNode)?;
        if node.generation != step.generation {
            return Err(InstalledWorldIssue::WorkloadGeneration);
        }
    }
    for reference in selected {
        if input.workload.iter().filter(|step| &step.profile_ref == reference).count() as u64
            > registry[reference].max_steps
        {
            return Err(InstalledWorldIssue::Bound);
        }
    }
    debug_assert!(!input.workload.is_empty());
    debug_assert!(!selected.is_empty());
    Ok(())
}
pub(super) fn validate_invariants(
    input: &InstalledWorldInput,
    registry: &alloc::collections::BTreeMap<crate::nominal::ArtifactRef, &InstalledExtensionProfile>,
    selected: &alloc::collections::BTreeSet<crate::nominal::ArtifactRef>,
) -> Result<(), InstalledWorldIssue> {
    let mut seen = alloc::collections::BTreeSet::new();
    for binding in &input.invariants {
        if !selected.contains(&binding.profile_ref) {
            return Err(InstalledWorldIssue::UnknownProfile);
        }
        if !seen.insert((&binding.profile_ref, &binding.invariant.invariant_ref)) {
            return Err(InstalledWorldIssue::DuplicateInvariant);
        }
        let profile = registry.get(&binding.profile_ref).ok_or(InstalledWorldIssue::UnknownProfile)?;
        if !profile.required_invariants.contains(&binding.invariant) {
            return Err(InstalledWorldIssue::WrongInvariant);
        }
    }
    for reference in selected {
        for required in &registry[reference].required_invariants {
            if !input
                .invariants
                .iter()
                .any(|binding| &binding.profile_ref == reference && &binding.invariant == required)
            {
                return Err(InstalledWorldIssue::MissingInvariant);
            }
        }
    }
    debug_assert_eq!(seen.len(), input.invariants.len());
    debug_assert!(input.invariants.len() >= selected.len());
    Ok(())
}

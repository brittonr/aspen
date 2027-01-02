//! Generic installed-consumer admission; no reference-product exception and no callbacks.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod rules;

use rules::*;

use super::*;

mod inputs {
    #[cfg(not(any(feature = "std", test)))]
    #[allow(unused_imports)]
    use crate::no_std_prelude::*;
    pub const MAX_INSTALLED_SIMULATION_ITEMS: usize = 128;
    #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
    pub struct InstalledInvariant {
        pub invariant_ref: crate::nominal::ArtifactRef,
        pub handler_ref: crate::nominal::ArtifactRef,
    }
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct InstalledExtensionProfile {
        pub profile_ref: crate::nominal::ArtifactRef,
        pub extension_id: crate::nominal::ServiceRef,
        pub service_generation: u64,
        pub core: super::super::ExtensionEngineIdentity,
        pub required_invariants: Vec<InstalledInvariant>,
        pub max_nodes: u64,
        pub max_steps: u64,
    }
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct InstalledNodeBinding {
        pub node_id: String,
        pub profile_ref: crate::nominal::ArtifactRef,
    }
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct InstalledWorkloadStep {
        pub sequence: u64,
        pub node_id: String,
        pub generation: u64,
        pub profile_ref: crate::nominal::ArtifactRef,
        pub request_ref: crate::nominal::ArtifactRef,
    }
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct InstalledInvariantBinding {
        pub profile_ref: crate::nominal::ArtifactRef,
        pub invariant: InstalledInvariant,
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledWorldInput {
    pub mechanisms: SimulatedWorldManifest,
    pub nodes: Vec<InstalledNodeBinding>,
    pub workload: Vec<InstalledWorkloadStep>,
    pub invariants: Vec<InstalledInvariantBinding>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedInstalledWorld {
    input: InstalledWorldInput,
    profiles: Vec<InstalledExtensionProfile>,
}
impl AdmittedInstalledWorld {
    pub fn input(&self) -> &InstalledWorldInput {
        &self.input
    }
    pub fn profiles(&self) -> &[InstalledExtensionProfile] {
        &self.profiles
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstalledWorldIssue {
    Mechanism(Vec<WorldIssue>),
    Bound,
    ReferenceWorkload,
    ReferenceInvariant,
    UnknownProfile,
    DuplicateProfile,
    InvalidProfile,
    MissingNode,
    DuplicateNode,
    WrongCore,
    WrongExtension,
    MissingInvariant,
    WrongInvariant,
    DuplicateInvariant,
    WorkloadSequence,
    WorkloadGeneration,
}

// r[impl molten.fabric_simulation.installed_extension_admission]
// r[impl molten.fabric_simulation.installed_extension_invariant_bindings]
// r[impl molten.fabric_simulation.installed_extension_same_core]
// r[impl molten.fabric_simulation.installed_extension_bounded_execution]
pub fn admit_installed_world(
    input: &InstalledWorldInput,
    registry: &[InstalledExtensionProfile],
) -> Result<AdmittedSimulatedWorld, InstalledWorldIssue> {
    let issues = super::admission::validate_installed_mechanisms(&input.mechanisms);
    if !issues.is_empty() {
        return Err(InstalledWorldIssue::Mechanism(issues));
    }
    validate_shape(input, registry)?;
    let profiles = profile_registry(registry)?;
    let selected = validate_nodes(input, &profiles)?;
    validate_workload(input, &profiles, &selected)?;
    validate_invariants(input, &profiles, &selected)?;
    let mut normalized = input.clone();
    normalized.mechanisms = super::admission::normalize_mechanisms(&input.mechanisms);
    normalized.nodes.sort_by(|left, right| left.node_id.cmp(&right.node_id));
    normalized.workload.sort_by_key(|step| step.sequence);
    normalized
        .invariants
        .sort_by(|left, right| (&left.profile_ref, &left.invariant).cmp(&(&right.profile_ref, &right.invariant)));
    let selected_profiles: Vec<_> = selected.iter().map(|reference| (*profiles[reference]).clone()).collect();
    debug_assert_eq!(selected_profiles.len(), selected.len());
    debug_assert_eq!(normalized.nodes.len(), input.nodes.len());
    Ok(AdmittedSimulatedWorld {
        manifest: normalized.mechanisms.clone(),
        installed: Some(AdmittedInstalledWorld {
            input: normalized,
            profiles: selected_profiles,
        }),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledEligibleChoice {
    pub choice: EligibleChoice,
    pub workload_sequence: u64,
    pub profile_ref: crate::nominal::ArtifactRef,
    pub request_ref: crate::nominal::ArtifactRef,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledChoicePlan {
    pub transition: SimulationSchedulerTransition,
    pub workload: InstalledWorkloadStep,
}
// r[impl molten.fabric_simulation.installed_extension_bounded_execution]
pub fn select_installed_workload_choice(
    world: &AdmittedSimulatedWorld,
    scheduler: &SimulationSchedulerState,
    eligible: &[InstalledEligibleChoice],
    recorded: Option<&str>,
) -> Result<InstalledChoicePlan, InstalledWorldIssue> {
    let installed = world.installed().ok_or(InstalledWorldIssue::UnknownProfile)?;
    if eligible.is_empty() || eligible.len() > MAX_INSTALLED_SIMULATION_ITEMS {
        return Err(InstalledWorldIssue::Bound);
    }
    for candidate in eligible {
        let step = installed
            .input
            .workload
            .iter()
            .find(|step| step.sequence == candidate.workload_sequence)
            .ok_or(InstalledWorldIssue::WorkloadSequence)?;
        if step.node_id != candidate.choice.node_id || step.generation != candidate.choice.generation {
            return Err(InstalledWorldIssue::WorkloadGeneration);
        }
        if step.profile_ref != candidate.profile_ref || step.request_ref != candidate.request_ref {
            return Err(InstalledWorldIssue::UnknownProfile);
        }
    }
    let choices: Vec<_> = eligible.iter().map(|candidate| candidate.choice.clone()).collect();
    let transition = select_simulation_choice(world, scheduler, &choices, recorded)
        .map_err(|_| InstalledWorldIssue::WorkloadSequence)?;
    let candidate = eligible
        .iter()
        .find(|candidate| candidate.choice == transition.record.selected)
        .ok_or(InstalledWorldIssue::WorkloadSequence)?;
    let workload = installed
        .input
        .workload
        .iter()
        .find(|step| step.sequence == candidate.workload_sequence)
        .ok_or(InstalledWorldIssue::WorkloadSequence)?
        .clone();
    debug_assert_eq!(workload.node_id, candidate.choice.node_id);
    debug_assert_eq!(workload.generation, candidate.choice.generation);
    Ok(InstalledChoicePlan { transition, workload })
}

pub use inputs::*;

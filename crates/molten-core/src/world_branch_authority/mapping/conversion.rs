use super::super::model::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) const fn basalt_capability_kind(kind: CapabilityKind) -> basalt::world_branch_authority::CapabilityClass {
    match kind {
        CapabilityKind::PublicArtifact => basalt::world_branch_authority::CapabilityClass::PublicArtifact,
        CapabilityKind::ScopedService => basalt::world_branch_authority::CapabilityClass::ScopedService,
        CapabilityKind::ExclusiveLease => basalt::world_branch_authority::CapabilityClass::ExclusiveLease,
        CapabilityKind::ExternalEffect => basalt::world_branch_authority::CapabilityClass::ExternalEffect,
        CapabilityKind::DeferredEffect => basalt::world_branch_authority::CapabilityClass::DeferredEffect,
        CapabilityKind::HostSecret => basalt::world_branch_authority::CapabilityClass::HostSecret,
        CapabilityKind::BearerCredential => basalt::world_branch_authority::CapabilityClass::BearerCredential,
    }
}

pub(super) const fn basalt_action(action: WorldBranchAction) -> basalt::world_branch_authority::BranchAction {
    match action {
        WorldBranchAction::Create => basalt::world_branch_authority::BranchAction::Create,
        WorldBranchAction::Activate => basalt::world_branch_authority::BranchAction::Activate,
        WorldBranchAction::Promote => basalt::world_branch_authority::BranchAction::Promote,
        WorldBranchAction::Simulate => basalt::world_branch_authority::BranchAction::Simulate,
        WorldBranchAction::Transfer => basalt::world_branch_authority::BranchAction::Transfer,
    }
}

pub(super) const fn current_fact(current: bool) -> basalt::world_branch_authority::CurrentFact {
    if current {
        basalt::world_branch_authority::CurrentFact::Current
    } else {
        basalt::world_branch_authority::CurrentFact::Stale
    }
}

pub(super) const fn world_mode(mode: basalt::world_branch_authority::BranchMode) -> WorldBranchMode {
    match mode {
        basalt::world_branch_authority::BranchMode::Copyable => WorldBranchMode::Copyable,
        basalt::world_branch_authority::BranchMode::Attenuated => WorldBranchMode::Attenuated,
        basalt::world_branch_authority::BranchMode::Linear => WorldBranchMode::Linear,
        basalt::world_branch_authority::BranchMode::SimulationOnly => WorldBranchMode::SimulationOnly,
        basalt::world_branch_authority::BranchMode::PromotionGated => WorldBranchMode::PromotionGated,
        basalt::world_branch_authority::BranchMode::ReplaceBeforeActivation => WorldBranchMode::ReplaceBeforeActivation,
        basalt::world_branch_authority::BranchMode::NonBranchable => WorldBranchMode::NonBranchable,
    }
}

pub(super) const fn world_obligation(
    obligation: basalt::world_branch_authority::BranchObligation,
) -> WorldBranchObligation {
    match obligation {
        basalt::world_branch_authority::BranchObligation::IndependentDestinationGrant => {
            WorldBranchObligation::IndependentDestinationGrant
        }
        basalt::world_branch_authority::BranchObligation::NarrowerDerivation => {
            WorldBranchObligation::NarrowerDerivation
        }
        basalt::world_branch_authority::BranchObligation::GenerationFencedTransfer => {
            WorldBranchObligation::GenerationFencedTransfer
        }
        basalt::world_branch_authority::BranchObligation::SourceDeactivation => {
            WorldBranchObligation::SourceDeactivation
        }
        basalt::world_branch_authority::BranchObligation::ExactSimulationAdapter => {
            WorldBranchObligation::ExactSimulationAdapter
        }
        basalt::world_branch_authority::BranchObligation::PromotionRecheck => WorldBranchObligation::PromotionRecheck,
        basalt::world_branch_authority::BranchObligation::ReleaseReservation => {
            WorldBranchObligation::ReleaseReservation
        }
        basalt::world_branch_authority::BranchObligation::FreshDestinationGrant => {
            WorldBranchObligation::FreshDestinationGrant
        }
        basalt::world_branch_authority::BranchObligation::DenyActivation => WorldBranchObligation::DenyActivation,
    }
}

pub(super) const fn world_diagnostic(
    diagnostic: basalt::world_branch_authority::BranchAuthorityDiagnostic,
) -> WorldBranchAuthorityDiagnostic {
    match diagnostic {
        basalt::world_branch_authority::BranchAuthorityDiagnostic::Admitted => WorldBranchAuthorityDiagnostic::Admitted,
        basalt::world_branch_authority::BranchAuthorityDiagnostic::PolicyMalformed
        | basalt::world_branch_authority::BranchAuthorityDiagnostic::UnknownCapabilityClass
        | basalt::world_branch_authority::BranchAuthorityDiagnostic::AmbiguousRules => {
            WorldBranchAuthorityDiagnostic::PolicyMalformed
        }
        basalt::world_branch_authority::BranchAuthorityDiagnostic::PolicyStale => {
            WorldBranchAuthorityDiagnostic::PolicyStale
        }
        basalt::world_branch_authority::BranchAuthorityDiagnostic::MappingLossy => {
            WorldBranchAuthorityDiagnostic::MappingLossy
        }
        basalt::world_branch_authority::BranchAuthorityDiagnostic::CurrentnessDenied => {
            WorldBranchAuthorityDiagnostic::CurrentnessDenied
        }
        basalt::world_branch_authority::BranchAuthorityDiagnostic::UcanCompositionMissing => {
            WorldBranchAuthorityDiagnostic::UcanCompositionMissing
        }
        basalt::world_branch_authority::BranchAuthorityDiagnostic::ScopeWidened => {
            WorldBranchAuthorityDiagnostic::ScopeWidened
        }
        basalt::world_branch_authority::BranchAuthorityDiagnostic::AttenuationNotNarrower => {
            WorldBranchAuthorityDiagnostic::AttenuationNotNarrower
        }
        basalt::world_branch_authority::BranchAuthorityDiagnostic::ActionModeMismatch => {
            WorldBranchAuthorityDiagnostic::ActionModeMismatch
        }
        basalt::world_branch_authority::BranchAuthorityDiagnostic::NonBranchable => {
            WorldBranchAuthorityDiagnostic::NonBranchable
        }
    }
}

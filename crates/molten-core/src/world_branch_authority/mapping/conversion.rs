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

pub(super) const fn basalt_action(action: LineageAction) -> basalt::world_branch_authority::BranchAction {
    match action {
        LineageAction::Create => basalt::world_branch_authority::BranchAction::Create,
        LineageAction::Activate => basalt::world_branch_authority::BranchAction::Activate,
        LineageAction::Promote => basalt::world_branch_authority::BranchAction::Promote,
        LineageAction::Simulate => basalt::world_branch_authority::BranchAction::Simulate,
        LineageAction::Transfer => basalt::world_branch_authority::BranchAction::Transfer,
    }
}

pub(super) const fn current_fact(current: bool) -> basalt::world_branch_authority::CurrentFact {
    if current {
        basalt::world_branch_authority::CurrentFact::Current
    } else {
        basalt::world_branch_authority::CurrentFact::Stale
    }
}

pub(super) const fn lineage_mode(mode: basalt::world_branch_authority::BranchMode) -> LineageMode {
    match mode {
        basalt::world_branch_authority::BranchMode::Copyable => LineageMode::Copyable,
        basalt::world_branch_authority::BranchMode::Attenuated => LineageMode::Attenuated,
        basalt::world_branch_authority::BranchMode::Linear => LineageMode::Linear,
        basalt::world_branch_authority::BranchMode::SimulationOnly => LineageMode::SimulationOnly,
        basalt::world_branch_authority::BranchMode::PromotionGated => LineageMode::PromotionGated,
        basalt::world_branch_authority::BranchMode::ReplaceBeforeActivation => LineageMode::ReplaceBeforeActivation,
        basalt::world_branch_authority::BranchMode::NonBranchable => LineageMode::NonBranchable,
    }
}

pub(super) const fn lineage_obligation(
    obligation: basalt::world_branch_authority::BranchObligation,
) -> LineageObligation {
    match obligation {
        basalt::world_branch_authority::BranchObligation::IndependentDestinationGrant => {
            LineageObligation::IndependentDestinationGrant
        }
        basalt::world_branch_authority::BranchObligation::NarrowerDerivation => LineageObligation::NarrowerDerivation,
        basalt::world_branch_authority::BranchObligation::GenerationFencedTransfer => {
            LineageObligation::GenerationFencedTransfer
        }
        basalt::world_branch_authority::BranchObligation::SourceDeactivation => LineageObligation::SourceDeactivation,
        basalt::world_branch_authority::BranchObligation::ExactSimulationAdapter => {
            LineageObligation::ExactSimulationAdapter
        }
        basalt::world_branch_authority::BranchObligation::PromotionRecheck => LineageObligation::PromotionRecheck,
        basalt::world_branch_authority::BranchObligation::ReleaseReservation => LineageObligation::ReleaseReservation,
        basalt::world_branch_authority::BranchObligation::FreshDestinationGrant => {
            LineageObligation::FreshDestinationGrant
        }
        basalt::world_branch_authority::BranchObligation::DenyActivation => LineageObligation::DenyActivation,
    }
}

pub(super) const fn lineage_diagnostic(
    diagnostic: basalt::world_branch_authority::BranchAuthorityDiagnostic,
) -> LineageGovDiagnostic {
    match diagnostic {
        basalt::world_branch_authority::BranchAuthorityDiagnostic::Admitted => LineageGovDiagnostic::Admitted,
        basalt::world_branch_authority::BranchAuthorityDiagnostic::PolicyMalformed
        | basalt::world_branch_authority::BranchAuthorityDiagnostic::UnknownCapabilityClass
        | basalt::world_branch_authority::BranchAuthorityDiagnostic::AmbiguousRules => {
            LineageGovDiagnostic::PolicyMalformed
        }
        basalt::world_branch_authority::BranchAuthorityDiagnostic::PolicyStale => LineageGovDiagnostic::PolicyStale,
        basalt::world_branch_authority::BranchAuthorityDiagnostic::MappingLossy => LineageGovDiagnostic::MappingLossy,
        basalt::world_branch_authority::BranchAuthorityDiagnostic::CurrentnessDenied => {
            LineageGovDiagnostic::CurrentnessDenied
        }
        basalt::world_branch_authority::BranchAuthorityDiagnostic::UcanCompositionMissing => {
            LineageGovDiagnostic::UcanCompositionMissing
        }
        basalt::world_branch_authority::BranchAuthorityDiagnostic::ScopeWidened => LineageGovDiagnostic::ScopeWidened,
        basalt::world_branch_authority::BranchAuthorityDiagnostic::AttenuationNotNarrower => {
            LineageGovDiagnostic::AttenuationNotNarrower
        }
        basalt::world_branch_authority::BranchAuthorityDiagnostic::ActionModeMismatch => {
            LineageGovDiagnostic::ActionModeMismatch
        }
        basalt::world_branch_authority::BranchAuthorityDiagnostic::NonBranchable => LineageGovDiagnostic::NonBranchable,
    }
}

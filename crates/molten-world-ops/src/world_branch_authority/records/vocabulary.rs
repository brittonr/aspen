pub(super) fn valid_obligation(value: &str) -> bool {
    matches!(
        value,
        "independent-destination-grant"
            | "narrower-derivation"
            | "generation-fenced-transfer"
            | "source-deactivation"
            | "exact-simulation-adapter"
            | "promotion-recheck"
            | "release-reservation"
            | "fresh-destination-grant"
            | "deny-activation"
    )
}

pub(super) fn valid_mode(value: &str) -> bool {
    matches!(
        value,
        "copyable"
            | "attenuated"
            | "linear"
            | "simulation-only"
            | "promotion-gated"
            | "replace-before-activation"
            | "non-branchable"
    )
}

pub(super) fn valid_diagnostic(value: &str) -> bool {
    matches!(
        value,
        "admitted"
            | "invalid-input"
            | "policy-malformed"
            | "policy-stale"
            | "mapping-lossy"
            | "currentness-denied"
            | "ucan-composition-missing"
            | "scope-widened"
            | "attenuation-not-narrower"
            | "action-mode-mismatch"
            | "non-branchable"
            | "observation-mismatch"
            | "missing-obligation-evidence"
            | "linear-ownership-ambiguous"
            | "simulation-adapter-missing"
            | "simulation-live-fallback"
            | "promotion-reservation-missing"
            | "promotion-dispatch-overclaim"
            | "bearer-material-present"
            | "receipt-authority-overclaim"
            | "activation-denied"
            | "activation-outcome-unknown"
    )
}

pub(super) fn valid_activation_outcome(value: &str) -> bool {
    matches!(value, "activated" | "denied" | "unknown")
}

pub(super) const fn diagnostic_text(
    diagnostic: molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic,
) -> &'static str {
    match diagnostic {
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::Admitted => "admitted",
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::InvalidInput => "invalid-input",
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::PolicyMalformed => "policy-malformed",
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::PolicyStale => "policy-stale",
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::MappingLossy => "mapping-lossy",
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::CurrentnessDenied => "currentness-denied",
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::UcanCompositionMissing => {
            "ucan-composition-missing"
        }
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::ScopeWidened => "scope-widened",
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::AttenuationNotNarrower => {
            "attenuation-not-narrower"
        }
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::ActionModeMismatch => {
            "action-mode-mismatch"
        }
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::NonBranchable => "non-branchable",
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::ObservationMismatch => {
            "observation-mismatch"
        }
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::MissingObligationEvidence => {
            "missing-obligation-evidence"
        }
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::LinearOwnershipAmbiguous => {
            "linear-ownership-ambiguous"
        }
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::SimulationAdapterMissing => {
            "simulation-adapter-missing"
        }
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::SimulationLiveFallback => {
            "simulation-live-fallback"
        }
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::PromotionReservationMissing => {
            "promotion-reservation-missing"
        }
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::PromotionDispatchOverclaim => {
            "promotion-dispatch-overclaim"
        }
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::BearerMaterialPresent => {
            "bearer-material-present"
        }
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::ReceiptAuthorityOverclaim => {
            "receipt-authority-overclaim"
        }
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::ActivationDenied => "activation-denied",
        molten_core::world_branch_authority::WorldBranchAuthorityDiagnostic::ActivationOutcomeUnknown => {
            "activation-outcome-unknown"
        }
    }
}

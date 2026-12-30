/// Explicit port for `molten-executable-extent` shadow staging & W^X admission.
pub trait ExtentAdmissionPort {
    /// Admit and remeasure the candidate executable extent for shadow staging.
    ///
    /// # Errors
    /// Fails closed with `ShadowUpgradeGateError::ExtentAdmissionDenied`.
    fn admit_extent(
        &mut self,
        candidate: &super::types::ShadowUpgradeCandidate,
    ) -> Result<String, super::types::ShadowUpgradeGateError>;
}

/// Explicit port for `molten-wasm-policy-core` component & capability admission.
pub trait WasmPolicyPort {
    /// Admit the candidate Wasm module against the active policy profile.
    ///
    /// # Errors
    /// Fails closed with `ShadowUpgradeGateError::WasmPolicyDenied`.
    fn admit_wasm_policy(
        &mut self,
        candidate: &super::types::ShadowUpgradeCandidate,
    ) -> Result<String, super::types::ShadowUpgradeGateError>;
}

/// Explicit port for `molten-spacewasm` isolated shadow-world state rebasing.
pub trait SpaceWasmShadowPort {
    /// Rebase live state onto the candidate Wasm module inside a shadow world.
    ///
    /// # Errors
    /// Fails closed with `ShadowUpgradeGateError::ShadowRebaseFailed`.
    fn rebase_in_shadow(
        &mut self,
        active: &super::types::ActiveWorldSnapshot,
        candidate: &super::types::ShadowUpgradeCandidate,
    ) -> Result<super::types::ShadowRebaseOutcome, super::types::ShadowUpgradeGateError>;
}

/// Explicit port for `molten-world-verification` shadow parity & fault-conformance checking.
pub trait WorldParityVerificationPort {
    /// Verify shadow-world state parity and crash-restart conformance before promotion.
    ///
    /// # Errors
    /// Fails closed with `ShadowUpgradeGateError::WorldVerificationDenied`.
    fn verify_shadow_world(
        &mut self,
        active: &super::types::ActiveWorldSnapshot,
        candidate: &super::types::ShadowUpgradeCandidate,
        rebased: &super::types::ShadowRebaseOutcome,
    ) -> Result<String, super::types::ShadowUpgradeGateError>;
}

/// Explicit port for `molten-reliability-model-core` SLO and rollback-drill evaluation.
pub trait ReliabilitySloPort {
    /// Evaluate shadow or post-promotion SLO metrics against reliability bounds.
    ///
    /// # Errors
    /// Fails closed with `ShadowUpgradeGateError::ReliabilitySloDenied`.
    fn evaluate_slo(
        &mut self,
        candidate: &super::types::ShadowUpgradeCandidate,
        rebased: &super::types::ShadowRebaseOutcome,
    ) -> Result<String, super::types::ShadowUpgradeGateError>;
}

//! Verification ports and non-constructible witnesses for `2-of-4` threshold quorum and offline
//! Break-Glass Local Recovery drills (`t6`).

use super::*;

/// Verification port bridging `molten-vault-core` FROST/threshold quorum receipts into
/// `molten-capability-authority-core`.
pub trait ThresholdApprovalVerifierPort {
    fn is_threshold_verifier_wired(&self) -> bool;

    fn verify_threshold_quorum(
        &self,
        claim: &ThresholdRootApprovalClaim,
        now_secs: u64,
    ) -> core::result::Result<(), ThresholdWitnessError>;
}

/// Fail-closed default [`ThresholdApprovalVerifierPort`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UnwiredThresholdApprovalVerifier;

impl ThresholdApprovalVerifierPort for UnwiredThresholdApprovalVerifier {
    fn is_threshold_verifier_wired(&self) -> bool {
        false
    }

    fn verify_threshold_quorum(
        &self,
        _claim: &ThresholdRootApprovalClaim,
        _now_secs: u64,
    ) -> core::result::Result<(), ThresholdWitnessError> {
        Err(ThresholdWitnessError::UnwiredThresholdVerifier)
    }
}

/// Verification port bridging tamper-evident `molten-vault-core` Break-Glass Local Recovery drill
/// receipts into `molten-capability-authority-core`.
pub trait BreakGlassDrillVerifierPort {
    fn is_break_glass_verifier_wired(&self) -> bool;

    fn verify_break_glass_drill(
        &self,
        claim: &BreakGlassDrillReceiptClaim,
        now_secs: u64,
    ) -> core::result::Result<(), ThresholdWitnessError>;
}

/// Fail-closed default [`BreakGlassDrillVerifierPort`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UnwiredBreakGlassDrillVerifier;

impl BreakGlassDrillVerifierPort for UnwiredBreakGlassDrillVerifier {
    fn is_break_glass_verifier_wired(&self) -> bool {
        false
    }

    fn verify_break_glass_drill(
        &self,
        _claim: &BreakGlassDrillReceiptClaim,
        _now_secs: u64,
    ) -> core::result::Result<(), ThresholdWitnessError> {
        Err(ThresholdWitnessError::UnwiredBreakGlassDrillVerifier)
    }
}

/// Non-constructible proof witness proving a `2-of-4` threshold quorum approved `action`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedThresholdQuorumWitness {
    pub(super) action: ThresholdRootAction,
    pub(super) cohort_id: alloc::string::String,
    pub(super) target_generation: u64,
    pub(super) participating_domains: alloc::vec::Vec<RootCustodyDomain>,
    pub(super) quorum_receipt_ref: alloc::string::String,
    pub(super) recorded_at_secs: u64,
    pub(super) witness_ref: alloc::string::String,
}

impl VerifiedThresholdQuorumWitness {
    #[must_use]
    pub const fn action(&self) -> ThresholdRootAction {
        self.action
    }

    #[must_use]
    pub fn cohort_id(&self) -> &str {
        &self.cohort_id
    }

    #[must_use]
    pub const fn target_generation(&self) -> u64 {
        self.target_generation
    }

    #[must_use]
    pub fn participating_domains(&self) -> &[RootCustodyDomain] {
        &self.participating_domains
    }

    #[must_use]
    pub fn quorum_receipt_ref(&self) -> &str {
        &self.quorum_receipt_ref
    }

    #[must_use]
    pub const fn recorded_at_secs(&self) -> u64 {
        self.recorded_at_secs
    }

    #[must_use]
    pub fn witness_ref(&self) -> &str {
        &self.witness_ref
    }
}

/// Non-constructible proof witness proving a fresh zero-network, zero-Raft Break-Glass Local
/// Recovery drill succeeded for `target_generation`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedBreakGlassDrillWitness {
    pub(super) node_id: alloc::string::String,
    pub(super) cohort_id: alloc::string::String,
    pub(super) target_generation: u64,
    pub(super) receipt_ref: alloc::string::String,
    pub(super) capability_ref: alloc::string::String,
    pub(super) recorded_at_secs: u64,
    pub(super) witness_ref: alloc::string::String,
}

impl VerifiedBreakGlassDrillWitness {
    #[must_use]
    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    #[must_use]
    pub fn cohort_id(&self) -> &str {
        &self.cohort_id
    }

    #[must_use]
    pub const fn target_generation(&self) -> u64 {
        self.target_generation
    }

    #[must_use]
    pub fn receipt_ref(&self) -> &str {
        &self.receipt_ref
    }

    #[must_use]
    pub fn capability_ref(&self) -> &str {
        &self.capability_ref
    }

    #[must_use]
    pub const fn recorded_at_secs(&self) -> u64 {
        self.recorded_at_secs
    }

    #[must_use]
    pub fn witness_ref(&self) -> &str {
        &self.witness_ref
    }
}

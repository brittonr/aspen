#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldHeadPortError {
    pub class: &'static str,
    pub message: String,
}

impl WorldHeadPortError {
    pub fn new(class: &'static str, message: impl Into<String>) -> Self {
        Self {
            class,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for WorldHeadPortError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.class, self.message)
    }
}

impl std::error::Error for WorldHeadPortError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldHeadSignerIdentity {
    pub producer_id: String,
    pub key_id: String,
    pub key_identity: artifact_auth_core::ArtifactRef,
}

/// Detached signature evidence for one world-head claim.
///
/// The carrier holds no role or authority: those are derived from the verified signed statement,
/// the authentication policy's trusted keys, and [`WorldHeadSignerAuthorityPort`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldHeadSignatureCarrier {
    pub producer_id: String,
    pub key_id: String,
    pub public_key_bytes: Vec<u8>,
    pub signature_bytes: Vec<u8>,
    pub key_generation: u64,
}

/// A signer whose statement verified against a trusted policy key, with the role that key's
/// policy-bound identity declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldHeadVerifiedSigner<'a> {
    pub key_identity_ref: &'a str,
    pub producer_id: &'a str,
    pub key_id: &'a str,
    pub role: molten_core::world_head::WorldHeadSignerRole,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldHeadFreshAdmission {
    pub authentication_passed: bool,
    pub authority: molten_core::world_head::WorldHeadAuthorityObservation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum WorldHeadMutationOutcome {
    Applied,
    AlreadyApplied,
    Stale,
    Uncertain,
}

impl WorldHeadMutationOutcome {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Applied => "applied",
            Self::AlreadyApplied => "already-applied",
            Self::Stale => "stale",
            Self::Uncertain => "uncertain",
        }
    }
}

pub trait WorldHeadSigningPort {
    fn signer_identity(
        &mut self,
        role: molten_core::world_head::WorldHeadSignerRole,
        policy_ref: &molten_core::world_head::WorldHeadPolicyRef,
    ) -> Result<WorldHeadSignerIdentity, WorldHeadPortError>;

    fn sign_statement(
        &mut self,
        statement: &artifact_auth_core::ArtifactStatement,
        role: molten_core::world_head::WorldHeadSignerRole,
        policy_ref: &molten_core::world_head::WorldHeadPolicyRef,
    ) -> Result<WorldHeadSignatureCarrier, WorldHeadPortError>;
}

/// Decides whether a verified signer currently holds mutation authority for a claim.
pub trait WorldHeadSignerAuthorityPort {
    fn signer_authority(
        &mut self,
        claim: &molten_core::world_head::WorldHeadClaim,
        signer: &WorldHeadVerifiedSigner<'_>,
    ) -> Result<bool, WorldHeadPortError>;
}

pub trait WorldHeadAuthorityPort: WorldHeadSignerAuthorityPort {
    fn observe_authority(
        &mut self,
        branch_id: &molten_core::world_head::WorldBranchId,
        policy_ref: &molten_core::world_head::WorldHeadPolicyRef,
        expected_generation: u64,
    ) -> Result<molten_core::world_head::WorldHeadAuthorityObservation, WorldHeadPortError>;
}

pub trait WorldHeadStatePort {
    fn read_head(
        &self,
        branch_id: &molten_core::world_head::WorldBranchId,
    ) -> Result<Option<molten_core::world_head::WorldHeadState>, WorldHeadPortError>;

    fn apply_transition<F>(
        &mut self,
        plan: &molten_core::world_head::WorldHeadTransitionPlan,
        receipt: &super::CanonicalWorldHeadTransitionReceipt,
        recheck: F,
    ) -> Result<WorldHeadMutationOutcome, WorldHeadPortError>
    where
        F: FnOnce(
            Option<&molten_core::world_head::WorldHeadState>,
        ) -> Result<WorldHeadFreshAdmission, WorldHeadPortError>;
}

pub trait WorldHeadConflictPort {
    fn record_conflict(
        &mut self,
        conflict: &molten_core::world_head::WorldHeadConflictSet,
        canonical: &super::CanonicalWorldHeadConflict,
    ) -> Result<(), WorldHeadPortError>;

    fn read_conflicts(
        &self,
        branch_id: &molten_core::world_head::WorldBranchId,
    ) -> Result<Vec<Vec<u8>>, WorldHeadPortError>;
}

pub trait WorldHeadReconciliationPort {
    fn record_uncertain_transition(
        &mut self,
        plan: &molten_core::world_head::WorldHeadTransitionPlan,
        receipt: &super::CanonicalWorldHeadTransitionReceipt,
    ) -> Result<(), WorldHeadPortError>;
}

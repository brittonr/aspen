//! Authority delegation, currentness, revocation cleanup, and `IOValue` admission shell for Aspen.

#![feature(register_tool)]
#![register_tool(octet)]
#![forbid(unsafe_code)]

pub mod hot_reload;
mod hotreload;
#[path = "state_view/mod.rs"]
mod inspect;
mod nobleadmit;
pub mod nominal;
mod ops;
#[cfg(test)]
mod parity;
#[path = "nonce_store/mod.rs"]
mod redemption;
#[cfg(test)]
mod tests;

pub mod noble_admit {
    pub use crate::nobleadmit::*;
}

pub mod nonce_store {
    pub use crate::redemption::*;
}

pub mod state_view {
    pub use crate::inspect::*;
}

mod facade {
    pub use crate::hot_reload::ActiveOperationalGrantSet;
    pub use crate::hot_reload::OperationalGrantHub;
    pub use crate::hot_reload::OperationalGrantWatcher;
    pub use crate::hot_reload::StartupProductionDecision;
    pub use crate::hot_reload::StartupProductionDecisionInput;
    pub use crate::hot_reload::StartupProductionOutcome;
}

mod storage_facade {
    pub use molten_actions::authority_kernel_failure;

    pub use crate::inspect::NamespaceReadView;
    pub use crate::inspect::NodeStateSummary;
    pub use crate::inspect::NodeStateView;
    pub use crate::inspect::ReadonlyEntrySummary;
    pub use crate::redemption::DurableNonceStore;
    pub use crate::redemption::NonceStoreError;
}

mod delegation_types {
    pub use molten_capability_authority_core::delegation::CAPABILITY_SCOPE_NON_CLAIM;
    pub use molten_capability_authority_core::delegation::ContextValueInput;
    pub use molten_capability_authority_core::delegation::Grant;
    pub use molten_capability_authority_core::delegation::GrantCurrentness;
    pub use molten_capability_authority_core::delegation::IdentityValueInput;
    pub use molten_capability_authority_core::delegation::ReceiptValueInput;
    pub use molten_capability_authority_core::delegation::RevocationValueInput;
}

mod rotation_types {
    pub use molten_capability_authority_core::hot_rotation::DEFAULT_OPERATIONAL_GRANT_TTL_SECS;
    pub use molten_capability_authority_core::hot_rotation::DEFAULT_ROTATION_LEAD_SECS;
    pub use molten_capability_authority_core::hot_rotation::HotRotationDenial;
    pub use molten_capability_authority_core::hot_rotation::HotRotationEvalInput;
    pub use molten_capability_authority_core::hot_rotation::UCAN_HOT_ROTATION_PLAN_DOMAIN;
    pub use molten_capability_authority_core::hot_rotation::UcanGrantState;
    pub use molten_capability_authority_core::hot_rotation::UcanHotRotationDecision;
    pub use molten_capability_authority_core::hot_rotation::UcanHotRotationPlan;
    pub use molten_capability_authority_core::hot_rotation::UcanHotRotationPolicy;
    pub use molten_capability_authority_core::hot_rotation::evaluate_hot_rotation;
    pub use molten_capability_authority_core::isolation;
}

mod enrollment_types {
    pub use molten_capability_authority_core::join_token::CLUSTER_JOIN_TOKEN_DOMAIN;
    pub use molten_capability_authority_core::join_token::ClusterJoinToken;
    pub use molten_capability_authority_core::join_token::JoinRole;
    pub use molten_capability_authority_core::join_token::JoinTokenIssueInput;
    pub use molten_capability_authority_core::join_token::JoinTokenLedger;
    pub use molten_capability_authority_core::join_token::JoinTokenLedgerConfig;
    pub use molten_capability_authority_core::join_token::JoinTokenRedemption;
    pub use molten_capability_authority_core::join_token::MAX_REDEEMED_JOIN_TOKENS;
}

mod shell_types {
    pub type Identity = molten_capability_authority_core::delegation::Identity<preserves::IOValue>;
    pub type Context = molten_capability_authority_core::delegation::Context<preserves::IOValue>;
    pub type Revocation = molten_capability_authority_core::delegation::Revocation<preserves::IOValue>;
    pub type Receipt = molten_capability_authority_core::delegation::Receipt<preserves::IOValue>;
    pub type Admission = molten_capability_authority_core::delegation::Admission<preserves::IOValue>;
    pub type LiveRef = molten_capability_authority_core::delegation::LiveRef<preserves::IOValue>;
    pub type GrantCurrentnessInput<'a> =
        molten_capability_authority_core::delegation::GrantCurrentnessInput<'a, preserves::IOValue>;
    /// Caller-independent facts for [`crate::admit_context`] and
    /// [`crate::gatekeeper_resolve_live_ref`]; see the kernel type for the trust rule.
    pub type ContextAdmissionInput<'a> =
        molten_capability_authority_core::delegation::ContextAdmissionInput<'a, preserves::IOValue>;
    /// Inputs for [`crate::admit_capability_scope`].
    pub type GrantScopeAdmissionInput<'a> =
        molten_capability_authority_core::delegation::GrantScopeAdmissionInput<'a, preserves::IOValue>;
}

pub use self::delegation_types::*;
pub use self::enrollment_types::*;
pub use self::facade::*;
pub use self::ops::*;
pub use self::rotation_types::*;
pub use self::shell_types::*;
pub use self::storage_facade::*;

type IoValue = preserves::IOValue;
type PackedValue = molten_preserves_core::model::PackedValue;
type Result<T, E = molten_node_host::error::Failure> = core::result::Result<T, E>;
type RuntimeAssertion = molten_dataspace_core::journal::RuntimeAssertion;

fn kernel<T>(result: molten_capability_authority_core::denial::Result<T>) -> Result<T> {
    result.map_err(authority_kernel_failure)
}

fn packed(value: &IoValue) -> Result<PackedValue> {
    molten_preserves_shell::packed_from_iovalue(value)
}

fn packed_all(values: &[IoValue]) -> Result<Vec<PackedValue>> {
    values.iter().map(packed).collect()
}

fn to_iovalue(value: &PackedValue) -> Result<IoValue> {
    molten_preserves_shell::iovalue_from_packed(value)
}

#[cfg(test)]
fn runtime_value(value: &IoValue) -> Result<molten_dataspace_core::datum::RuntimeValue> {
    Ok(molten_dataspace_core::datum::RuntimeValue::new(packed(value)?))
}

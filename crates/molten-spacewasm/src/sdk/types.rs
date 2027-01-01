//! Schema constants, capability definitions, budgets, audit receipts, errors, and backend port
//! trait for the SpaceWasm typed effect surface.

/// Canonical profile identifier for the typed WIT effect surface.
pub const EFFECT_PROFILE_ID: &str = "molten.wasm.component.effects.v1";
/// Canonical schema identifier for typed WIT effect requests.
pub const EFFECT_REQUEST_SCHEMA: &str = "molten.component-effect-request.v1";
/// Canonical schema identifier for typed WIT effect responses.
pub const EFFECT_RESPONSE_SCHEMA: &str = "molten.component-effect-response.v1";
/// Canonical schema identifier for structured effect audit receipts.
pub const EFFECT_AUDIT_RECEIPT_SCHEMA: &str = "molten.component-effect-audit-receipt.v1";
/// Canonical WIT host import name for effect envelopes.
pub const EFFECT_HOSTCALL_NAME: &str = "effect-request";

pub(super) const REQUEST_LABEL: &str = "component-effect-request-v1";
pub(super) const RESPONSE_LABEL: &str = "component-effect-response-v1";
pub(super) const AUDIT_LABEL: &str = "component-effect-audit-receipt-v1";

/// Explicit closed set of actor effect capabilities enforced fail-closed by
/// [`super::TypedEffectDispatcher`].
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum EffectCapability {
    KvRead,
    KvWrite,
    DataspaceAssert,
    DataspaceRetract,
    TimerSchedule,
    BlobGet,
    BlobPut,
    EmitTelemetry,
}

impl EffectCapability {
    pub const ALL: [Self; 8] = [
        Self::KvRead,
        Self::KvWrite,
        Self::DataspaceAssert,
        Self::DataspaceRetract,
        Self::TimerSchedule,
        Self::BlobGet,
        Self::BlobPut,
        Self::EmitTelemetry,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::KvRead => "kv.read",
            Self::KvWrite => "kv.write",
            Self::DataspaceAssert => "dataspace.assert",
            Self::DataspaceRetract => "dataspace.retract",
            Self::TimerSchedule => "timer.schedule",
            Self::BlobGet => "blob.get",
            Self::BlobPut => "blob.put",
            Self::EmitTelemetry => "telemetry.emit",
        }
    }
}

impl std::fmt::Display for EffectCapability {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Strict per-turn fuel, payload-size, memory, and effect-count ceilings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EffectBudget {
    pub max_fuel: u64,
    pub fuel_per_effect: u64,
    pub max_payload_bytes: u64,
    pub max_effects_per_turn: u32,
    pub max_memory_bytes: u64,
}

impl Default for EffectBudget {
    fn default() -> Self {
        Self {
            max_fuel: 100_000,
            fuel_per_effect: 250,
            max_payload_bytes: 65_536,
            max_effects_per_turn: 64,
            max_memory_bytes: 262_144,
        }
    }
}

impl EffectBudget {
    pub fn validate(&self) -> Result<(), EffectDispatchError> {
        let is_fuel_valid = self.max_fuel != 0 && self.fuel_per_effect != 0 && self.fuel_per_effect <= self.max_fuel;
        let is_limits_valid =
            self.max_payload_bytes != 0 && self.max_effects_per_turn != 0 && self.max_memory_bytes != 0;
        if !is_fuel_valid || !is_limits_valid {
            return Err(EffectDispatchError::InvalidBudget);
        }
        Ok(())
    }
}

/// Deterministic outcome recorded in [`EffectAuditReceipt`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum EffectAuditOutcome {
    Allowed,
    DeniedUndeclared,
    DeniedCapability,
    DeniedPayloadLimit,
    DeniedEffectCount,
    DeniedFuelExhausted,
    DeniedBackendFailure,
}

impl EffectAuditOutcome {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Allowed => "allowed",
            Self::DeniedUndeclared => "denied-undeclared",
            Self::DeniedCapability => "denied-capability",
            Self::DeniedPayloadLimit => "denied-payload-limit",
            Self::DeniedEffectCount => "denied-effect-count",
            Self::DeniedFuelExhausted => "denied-fuel-exhausted",
            Self::DeniedBackendFailure => "denied-backend-failure",
        }
    }
}

/// Deterministic structured audit receipt emitted for every effect dispatch attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectAuditReceipt {
    pub schema: String,
    pub profile_id: String,
    pub actor_id: String,
    pub turn: u64,
    pub sequence: u32,
    pub effect_id: String,
    pub capability: Option<EffectCapability>,
    pub request_ref: String,
    pub response_ref: Option<String>,
    pub fuel_charged: u64,
    pub payload_bytes: u64,
    pub outcome: EffectAuditOutcome,
    pub receipt_ref: String,
}

/// Fail-closed dispatch error for the SpaceWasm typed effect runtime.
#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum EffectDispatchError {
    InvalidBudget,
    Codec(String),
    UndeclaredEffect {
        effect_id: String,
    },
    CapabilityDenied {
        actor_id: String,
        capability: EffectCapability,
    },
    PayloadLimitExceeded {
        observed: u64,
        max_bytes: u64,
    },
    EffectCountExceeded {
        observed: u32,
        max_effects: u32,
    },
    FuelExhausted {
        requested: u64,
        remaining: u64,
    },
    MemoryExceeded {
        requested: u64,
        remaining: u64,
    },
    BackendFailure {
        effect_id: String,
        detail: String,
    },
    UnexpectedResponse {
        expected: &'static str,
    },
}

impl EffectDispatchError {
    /// Maps typed effect failures into SpaceWasm's canonical [`continuation::Failure`] classes.
    pub fn into_spacewasm_failure(self) -> crate::continuation::Failure {
        match self {
            Self::UndeclaredEffect { effect_id } => {
                crate::continuation::Failure::Denied(format!("undeclared-effect:{effect_id}"))
            }
            Self::CapabilityDenied { capability, .. } => {
                crate::continuation::Failure::Denied(format!("capability-denied:{}", capability.as_str()))
            }
            Self::PayloadLimitExceeded { .. } | Self::MemoryExceeded { .. } => crate::continuation::Failure::Memory,
            Self::EffectCountExceeded { .. } => crate::continuation::Failure::Denied("effect-count-exceeded".into()),
            Self::FuelExhausted { .. } => crate::continuation::Failure::TotalFuel,
            Self::Codec(msg) => crate::continuation::Failure::Trap(format!("effect-codec:{msg}")),
            Self::InvalidBudget => crate::continuation::Failure::Proof("invalid-effect-budget".into()),
            Self::BackendFailure { effect_id, detail } => {
                crate::continuation::Failure::Harness(format!("effect-backend:{effect_id}:{detail}"))
            }
            Self::UnexpectedResponse { expected } => {
                crate::continuation::Failure::Trap(format!("unexpected-response:{expected}"))
            }
        }
    }
}

/// Backend port executing authorized typed effects for SpaceWasm actors.
pub trait EffectBackend {
    fn execute_effect(
        &mut self,
        actor_id: &str,
        request: &super::envelope::EffectRequest,
    ) -> Result<super::envelope::EffectResponse, String>;
}

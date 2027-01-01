//! Codec, guest-guard, and host-dispatch error types plus deterministic effect audit receipts.

const AUDIT_RECEIPT_RECORD_LABEL: &str = "component-effect-audit-receipt-v1";

/// Errors produced when encoding or decoding canonical Preserves effect envelopes.
#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum EffectCodecError {
    PayloadTooLarge { observed: u64, max_bytes: u64 },
    DecodeFailed(alloc::string::String),
    InvalidEnvelope(alloc::string::String),
}

impl core::fmt::Display for EffectCodecError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::PayloadTooLarge { observed, max_bytes } => {
                write!(f, "effect envelope size {observed} exceeds limit {max_bytes}")
            }
            Self::DecodeFailed(msg) => write!(f, "canonical effect decode failed: {msg}"),
            Self::InvalidEnvelope(msg) => write!(f, "invalid effect envelope: {msg}"),
        }
    }
}

/// Errors raised when a guest actor breaches its local fuel, memory, or effect ceiling.
#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum GuestGuardError {
    FuelExhausted { requested: u64, remaining: u64 },
    MemoryExceeded { requested: u64, remaining: u64 },
    EffectLimitExceeded { max_effects: u32 },
}

impl core::fmt::Display for GuestGuardError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::FuelExhausted { requested, remaining } => {
                write!(f, "guest fuel exhausted: requested {requested}, remaining {remaining}")
            }
            Self::MemoryExceeded { requested, remaining } => {
                write!(f, "guest memory limit exceeded: requested {requested}B, remaining {remaining}B")
            }
            Self::EffectLimitExceeded { max_effects } => {
                write!(f, "guest effect limit exceeded (max {max_effects})")
            }
        }
    }
}

/// Deterministic outcome recorded in an [`EffectAuditReceipt`].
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

/// Deterministic structured audit receipt emitted for every attempted effect dispatch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectAuditReceipt {
    pub schema: alloc::string::String,
    pub profile_id: alloc::string::String,
    pub actor_id: alloc::string::String,
    pub turn: u64,
    pub sequence: u32,
    pub effect_id: alloc::string::String,
    pub capability: Option<super::EffectCapability>,
    pub request_ref: alloc::string::String,
    pub response_ref: Option<alloc::string::String>,
    pub fuel_charged: u64,
    pub payload_bytes: u64,
    pub outcome: EffectAuditOutcome,
    pub receipt_ref: alloc::string::String,
}

impl EffectAuditReceipt {
    /// Encodes the receipt fields (excluding `receipt_ref`) into canonical packed Preserves.
    pub fn canonical_body(&self) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::build::record(AUDIT_RECEIPT_RECORD_LABEL, alloc::vec![
            molten_preserves_core::build::string(&self.schema),
            molten_preserves_core::build::string(&self.profile_id),
            molten_preserves_core::build::string(&self.actor_id),
            molten_preserves_core::build::u64_value(self.turn),
            molten_preserves_core::build::u64_value(u64::from(self.sequence)),
            molten_preserves_core::build::string(&self.effect_id),
            molten_preserves_core::build::string(self.capability.map_or("undeclared", super::EffectCapability::as_str)),
            molten_preserves_core::build::string(&self.request_ref),
            molten_preserves_core::build::string(self.response_ref.as_deref().unwrap_or("none")),
            molten_preserves_core::build::u64_value(self.fuel_charged),
            molten_preserves_core::build::u64_value(self.payload_bytes),
            molten_preserves_core::build::string(self.outcome.as_str()),
        ])
    }
}

/// Fail-closed dispatch error returned by [`super::TypedEffectDispatcher`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum EffectDispatchError {
    InvalidBudget(&'static str),
    Codec(EffectCodecError),
    UndeclaredEffect {
        effect_id: alloc::string::String,
    },
    CapabilityDenied {
        actor_id: alloc::string::String,
        capability: super::EffectCapability,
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
    BackendFailure {
        effect_id: alloc::string::String,
        detail: alloc::string::String,
    },
    UnexpectedResponse {
        expected: &'static str,
    },
    GuestGuard(GuestGuardError),
}

impl core::fmt::Display for EffectDispatchError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidBudget(msg) => write!(f, "invalid effect budget: {msg}"),
            Self::Codec(err) => write!(f, "effect codec error: {err}"),
            Self::UndeclaredEffect { effect_id } => {
                write!(f, "undeclared effect '{effect_id}' denied fail-closed")
            }
            Self::CapabilityDenied { actor_id, capability } => {
                write!(f, "actor '{actor_id}' lacks required capability '{capability}'")
            }
            Self::PayloadLimitExceeded { observed, max_bytes } => {
                write!(f, "effect payload {observed} bytes exceeds ceiling {max_bytes}")
            }
            Self::EffectCountExceeded { observed, max_effects } => {
                write!(f, "effect count {observed} exceeds turn limit {max_effects}")
            }
            Self::FuelExhausted { requested, remaining } => {
                write!(f, "effect fuel exhausted: requested {requested}, remaining {remaining}")
            }
            Self::BackendFailure { effect_id, detail } => {
                write!(f, "effect '{effect_id}' backend failure: {detail}")
            }
            Self::UnexpectedResponse { expected } => {
                write!(f, "unexpected effect response variant; expected {expected}")
            }
            Self::GuestGuard(err) => write!(f, "guest guard violation: {err}"),
        }
    }
}

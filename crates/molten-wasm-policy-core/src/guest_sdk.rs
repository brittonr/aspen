//! `#![no_std]` Guest Actor SDK and capability-gated typed WIT effect runtime
//! for `molten.wasm.component.effects.v1`.
//!
//! Reduces a fabric actor from hundreds of lines of raw allocator/Preserves glue to a
//! small typed [`FabricActor`] implementation (<50 LOC) backed by canonical packed
//! Preserves effect envelopes, bounded fuel/memory/effect guards, explicit fail-closed
//! per-actor capability allowlists, and deterministic [`EffectAuditReceipt`] emission.

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use molten_preserves_core::build;
use molten_preserves_core::model::PackedValue;
use molten_preserves_core::reader::DecodeLimits;
use molten_preserves_core::reader::decode_canonical;
use molten_preserves_core::writer::encode_canonical;

/// Canonical profile identifier for the typed WIT effect runtime.
pub const EFFECT_RUNTIME_PROFILE_ID: &str = crate::component::profile::HOST_PROFILE_ID;
/// Canonical schema identifier for typed WIT effect requests.
pub const EFFECT_REQUEST_SCHEMA: &str = "molten.component-effect-request.v1";
/// Canonical schema identifier for typed WIT effect responses.
pub const EFFECT_RESPONSE_SCHEMA: &str = "molten.component-effect-response.v1";
/// Canonical schema identifier for deterministic effect audit receipts.
pub const EFFECT_AUDIT_RECEIPT_SCHEMA: &str = "molten.component-effect-audit-receipt.v1";

/// Default maximum encoded request/response envelope size in bytes (64 KiB).
pub const DEFAULT_MAX_EFFECT_PAYLOAD_BYTES: usize = 65_536;
/// Default fuel ceiling per actor turn.
pub const DEFAULT_TURN_FUEL_BUDGET: u64 = 100_000;
/// Default fuel cost charged per effect invocation.
pub const DEFAULT_FUEL_PER_EFFECT: u64 = 250;
/// Default maximum effect calls permitted in one actor turn.
pub const DEFAULT_MAX_EFFECTS_PER_TURN: u32 = 64;
/// Default guest scratch memory budget in bytes (256 KiB).
pub const DEFAULT_GUEST_MEMORY_LIMIT_BYTES: usize = 262_144;

const MAX_DECODE_DEPTH: u64 = 32;
const MAX_DECODE_NODES: u64 = 4_096;
const MAX_DECODE_ITEMS: u64 = 1_024;
const REQUEST_RECORD_LABEL: &str = "component-effect-request-v1";
const RESPONSE_RECORD_LABEL: &str = "component-effect-response-v1";
const AUDIT_RECEIPT_RECORD_LABEL: &str = "component-effect-audit-receipt-v1";

/// Explicit, closed set of capabilities gated by [`TypedEffectDispatcher`].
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
    /// Complete ordered list of all declared capabilities in `molten.wasm.component.effects.v1`.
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

    /// Canonical wire identifier for this capability.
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

    /// Parses a canonical wire identifier into an [`EffectCapability`], failing closed on unknowns.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "kv.read" => Some(Self::KvRead),
            "kv.write" => Some(Self::KvWrite),
            "dataspace.assert" => Some(Self::DataspaceAssert),
            "dataspace.retract" => Some(Self::DataspaceRetract),
            "timer.schedule" => Some(Self::TimerSchedule),
            "blob.get" => Some(Self::BlobGet),
            "blob.put" => Some(Self::BlobPut),
            "telemetry.emit" => Some(Self::EmitTelemetry),
            _ => None,
        }
    }
}

impl fmt::Display for EffectCapability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Fail-closed per-actor capability allowlist. Empty by default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActorCapabilityAllowlist {
    allowed: BTreeSet<EffectCapability>,
}

impl ActorCapabilityAllowlist {
    /// Constructs an empty allowlist that denies every effect.
    pub const fn empty() -> Self {
        Self {
            allowed: BTreeSet::new(),
        }
    }

    /// Constructs an allowlist from an explicit slice of capabilities.
    pub fn from_capabilities(capabilities: &[EffectCapability]) -> Self {
        let mut allowed = BTreeSet::new();
        for cap in capabilities {
            allowed.insert(*cap);
        }
        Self { allowed }
    }

    /// Grants one explicit capability.
    pub fn allow(&mut self, capability: EffectCapability) {
        self.allowed.insert(capability);
    }

    /// Returns `true` iff `capability` is explicitly present in the allowlist.
    pub fn allows(&self, capability: EffectCapability) -> bool {
        self.allowed.contains(&capability)
    }

    /// Returns the number of granted capabilities.
    pub fn len(&self) -> usize {
        self.allowed.len()
    }

    /// Returns `true` when no capabilities are granted.
    pub fn is_empty(&self) -> bool {
        self.allowed.is_empty()
    }

    /// Returns the canonically ordered capability set.
    pub fn capabilities(&self) -> &BTreeSet<EffectCapability> {
        &self.allowed
    }
}

/// Strict per-turn fuel, payload-size, memory, and effect-count ceilings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EffectBudget {
    pub max_fuel: u64,
    pub fuel_per_effect: u64,
    pub max_payload_bytes: usize,
    pub max_effects_per_turn: u32,
    pub max_memory_bytes: usize,
}

impl Default for EffectBudget {
    fn default() -> Self {
        Self {
            max_fuel: DEFAULT_TURN_FUEL_BUDGET,
            fuel_per_effect: DEFAULT_FUEL_PER_EFFECT,
            max_payload_bytes: DEFAULT_MAX_EFFECT_PAYLOAD_BYTES,
            max_effects_per_turn: DEFAULT_MAX_EFFECTS_PER_TURN,
            max_memory_bytes: DEFAULT_GUEST_MEMORY_LIMIT_BYTES,
        }
    }
}

impl EffectBudget {
    /// Validates that every ceiling is strictly positive and internally coherent.
    pub fn validate(&self) -> Result<(), EffectDispatchError> {
        if self.max_fuel == 0 {
            return Err(EffectDispatchError::InvalidBudget("max_fuel must be positive"));
        }
        if self.fuel_per_effect == 0 || self.fuel_per_effect > self.max_fuel {
            return Err(EffectDispatchError::InvalidBudget("fuel_per_effect must be positive and <= max_fuel"));
        }
        if self.max_payload_bytes == 0 {
            return Err(EffectDispatchError::InvalidBudget("max_payload_bytes must be positive"));
        }
        if self.max_effects_per_turn == 0 {
            return Err(EffectDispatchError::InvalidBudget("max_effects_per_turn must be positive"));
        }
        if self.max_memory_bytes == 0 {
            return Err(EffectDispatchError::InvalidBudget("max_memory_bytes must be positive"));
        }
        Ok(())
    }
}

/// Errors produced when encoding or decoding canonical Preserves effect envelopes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectCodecError {
    PayloadTooLarge { observed: usize, limit: usize },
    DecodeFailed(String),
    InvalidEnvelope(String),
}

impl fmt::Display for EffectCodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PayloadTooLarge { observed, limit } => {
                write!(f, "effect envelope size {observed} exceeds limit {limit}")
            }
            Self::DecodeFailed(msg) => write!(f, "canonical effect decode failed: {msg}"),
            Self::InvalidEnvelope(msg) => write!(f, "invalid effect envelope: {msg}"),
        }
    }
}

/// Typed WIT effect request envelope for `molten.wasm.component.effects.v1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectRequest {
    KvRead {
        key: String,
    },
    KvWrite {
        key: String,
        value: Vec<u8>,
    },
    DataspaceAssert {
        assertion: Vec<u8>,
    },
    DataspaceRetract {
        handle: String,
    },
    TimerSchedule {
        timer_id: String,
        delay_ticks: u64,
    },
    BlobGet {
        content_ref: String,
    },
    BlobPut {
        payload: Vec<u8>,
    },
    EmitTelemetry {
        metric: String,
        value: u64,
    },
    /// Explicitly captures any undeclared/unknown wire effect so dispatch always fails closed.
    Unknown {
        effect_id: String,
        payload: Vec<u8>,
    },
}

impl EffectRequest {
    /// Returns the required capability, or `None` for undeclared effects (which fail closed).
    pub const fn required_capability(&self) -> Option<EffectCapability> {
        match self {
            Self::KvRead { .. } => Some(EffectCapability::KvRead),
            Self::KvWrite { .. } => Some(EffectCapability::KvWrite),
            Self::DataspaceAssert { .. } => Some(EffectCapability::DataspaceAssert),
            Self::DataspaceRetract { .. } => Some(EffectCapability::DataspaceRetract),
            Self::TimerSchedule { .. } => Some(EffectCapability::TimerSchedule),
            Self::BlobGet { .. } => Some(EffectCapability::BlobGet),
            Self::BlobPut { .. } => Some(EffectCapability::BlobPut),
            Self::EmitTelemetry { .. } => Some(EffectCapability::EmitTelemetry),
            Self::Unknown { .. } => None,
        }
    }

    /// Canonical wire effect identifier.
    pub fn effect_id(&self) -> &str {
        match self {
            Self::KvRead { .. } => EffectCapability::KvRead.as_str(),
            Self::KvWrite { .. } => EffectCapability::KvWrite.as_str(),
            Self::DataspaceAssert { .. } => EffectCapability::DataspaceAssert.as_str(),
            Self::DataspaceRetract { .. } => EffectCapability::DataspaceRetract.as_str(),
            Self::TimerSchedule { .. } => EffectCapability::TimerSchedule.as_str(),
            Self::BlobGet { .. } => EffectCapability::BlobGet.as_str(),
            Self::BlobPut { .. } => EffectCapability::BlobPut.as_str(),
            Self::EmitTelemetry { .. } => EffectCapability::EmitTelemetry.as_str(),
            Self::Unknown { effect_id, .. } => effect_id.as_str(),
        }
    }

    /// Encodes the request as a canonical packed Preserves value.
    pub fn to_packed(&self) -> PackedValue {
        let variant_fields = match self {
            Self::KvRead { key } => vec![build::string(key)],
            Self::KvWrite { key, value } => vec![build::string(key), PackedValue::ByteString(value.clone())],
            Self::DataspaceAssert { assertion } => vec![PackedValue::ByteString(assertion.clone())],
            Self::DataspaceRetract { handle } => vec![build::string(handle)],
            Self::TimerSchedule { timer_id, delay_ticks } => {
                vec![build::string(timer_id), build::u64_value(*delay_ticks)]
            }
            Self::BlobGet { content_ref } => vec![build::string(content_ref)],
            Self::BlobPut { payload } => vec![PackedValue::ByteString(payload.clone())],
            Self::EmitTelemetry { metric, value } => vec![build::string(metric), build::u64_value(*value)],
            Self::Unknown { payload, .. } => vec![PackedValue::ByteString(payload.clone())],
        };
        build::record(REQUEST_RECORD_LABEL, vec![
            build::string(EFFECT_REQUEST_SCHEMA),
            build::string(self.effect_id()),
            build::sequence(variant_fields),
        ])
    }

    /// Encodes the request into canonical packed Preserves wire bytes.
    pub fn encode_canonical(&self) -> Vec<u8> {
        encode_canonical(&self.to_packed())
    }

    /// Computes the canonical `blake3:` content reference of this request.
    pub fn content_ref(&self) -> String {
        crate::refs::content_ref(&self.encode_canonical())
    }

    /// Decodes a canonical packed Preserves wire request subject to `max_bytes`.
    pub fn decode_canonical(bytes: &[u8], max_bytes: usize) -> Result<Self, EffectCodecError> {
        if bytes.len() > max_bytes {
            return Err(EffectCodecError::PayloadTooLarge {
                observed: bytes.len(),
                limit: max_bytes,
            });
        }
        let limits = DecodeLimits {
            max_bytes: max_bytes as u64,
            max_depth: MAX_DECODE_DEPTH,
            max_nodes: MAX_DECODE_NODES,
            max_container_items: MAX_DECODE_ITEMS,
        };
        let value = decode_canonical(bytes, &limits).map_err(|e| EffectCodecError::DecodeFailed(format!("{e:?}")))?;
        let fields = expect_record(&value, REQUEST_RECORD_LABEL, 3)?;
        let schema = expect_string(&fields[0], "request.schema")?;
        if schema != EFFECT_REQUEST_SCHEMA {
            return Err(EffectCodecError::InvalidEnvelope(format!("unsupported request schema '{schema}'")));
        }
        let effect_id = expect_string(&fields[1], "request.effect_id")?;
        let args = expect_sequence(&fields[2], "request.args")?;
        decode_request_variant(effect_id, args)
    }
}

fn decode_request_variant(effect_id: &str, args: &[PackedValue]) -> Result<EffectRequest, EffectCodecError> {
    match effect_id {
        "kv.read" => {
            expect_arity(args, 1, "kv.read")?;
            Ok(EffectRequest::KvRead {
                key: expect_string(&args[0], "kv.read.key")?.to_string(),
            })
        }
        "kv.write" => {
            expect_arity(args, 2, "kv.write")?;
            Ok(EffectRequest::KvWrite {
                key: expect_string(&args[0], "kv.write.key")?.to_string(),
                value: expect_bytes(&args[1], "kv.write.value")?.to_vec(),
            })
        }
        "dataspace.assert" => {
            expect_arity(args, 1, "dataspace.assert")?;
            Ok(EffectRequest::DataspaceAssert {
                assertion: expect_bytes(&args[0], "dataspace.assert.assertion")?.to_vec(),
            })
        }
        "dataspace.retract" => {
            expect_arity(args, 1, "dataspace.retract")?;
            Ok(EffectRequest::DataspaceRetract {
                handle: expect_string(&args[0], "dataspace.retract.handle")?.to_string(),
            })
        }
        "timer.schedule" => {
            expect_arity(args, 2, "timer.schedule")?;
            Ok(EffectRequest::TimerSchedule {
                timer_id: expect_string(&args[0], "timer.schedule.timer_id")?.to_string(),
                delay_ticks: expect_u64(&args[1], "timer.schedule.delay_ticks")?,
            })
        }
        "blob.get" => {
            expect_arity(args, 1, "blob.get")?;
            Ok(EffectRequest::BlobGet {
                content_ref: expect_string(&args[0], "blob.get.content_ref")?.to_string(),
            })
        }
        "blob.put" => {
            expect_arity(args, 1, "blob.put")?;
            Ok(EffectRequest::BlobPut {
                payload: expect_bytes(&args[0], "blob.put.payload")?.to_vec(),
            })
        }
        "telemetry.emit" => {
            expect_arity(args, 2, "telemetry.emit")?;
            Ok(EffectRequest::EmitTelemetry {
                metric: expect_string(&args[0], "telemetry.emit.metric")?.to_string(),
                value: expect_u64(&args[1], "telemetry.emit.value")?,
            })
        }
        other => {
            let payload = args
                .first()
                .and_then(|v| match v {
                    PackedValue::ByteString(b) => Some(b.clone()),
                    _ => None,
                })
                .unwrap_or_default();
            Ok(EffectRequest::Unknown {
                effect_id: other.to_string(),
                payload,
            })
        }
    }
}

/// Typed WIT effect response envelope for `molten.wasm.component.effects.v1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectResponse {
    KvValue(Option<Vec<u8>>),
    Ack,
    DataspaceHandle(String),
    BlobBytes(Vec<u8>),
    BlobStored { content_ref: String },
    Denied { code: String, detail: String },
}

impl EffectResponse {
    /// Encodes the response as a canonical packed Preserves value.
    pub fn to_packed(&self) -> PackedValue {
        let (tag, payload) = match self {
            Self::KvValue(None) => ("kv-miss", Vec::new()),
            Self::KvValue(Some(bytes)) => ("kv-hit", vec![PackedValue::ByteString(bytes.clone())]),
            Self::Ack => ("ack", Vec::new()),
            Self::DataspaceHandle(handle) => ("dataspace-handle", vec![build::string(handle)]),
            Self::BlobBytes(bytes) => ("blob-bytes", vec![PackedValue::ByteString(bytes.clone())]),
            Self::BlobStored { content_ref } => ("blob-stored", vec![build::string(content_ref)]),
            Self::Denied { code, detail } => ("denied", vec![build::string(code), build::string(detail)]),
        };
        build::record(RESPONSE_RECORD_LABEL, vec![
            build::string(EFFECT_RESPONSE_SCHEMA),
            build::string(tag),
            build::sequence(payload),
        ])
    }

    /// Encodes the response into canonical packed Preserves wire bytes.
    pub fn encode_canonical(&self) -> Vec<u8> {
        encode_canonical(&self.to_packed())
    }

    /// Computes the canonical `blake3:` content reference of this response.
    pub fn content_ref(&self) -> String {
        crate::refs::content_ref(&self.encode_canonical())
    }

    /// Decodes a canonical packed Preserves wire response subject to `max_bytes`.
    pub fn decode_canonical(bytes: &[u8], max_bytes: usize) -> Result<Self, EffectCodecError> {
        if bytes.len() > max_bytes {
            return Err(EffectCodecError::PayloadTooLarge {
                observed: bytes.len(),
                limit: max_bytes,
            });
        }
        let limits = DecodeLimits {
            max_bytes: max_bytes as u64,
            max_depth: MAX_DECODE_DEPTH,
            max_nodes: MAX_DECODE_NODES,
            max_container_items: MAX_DECODE_ITEMS,
        };
        let value = decode_canonical(bytes, &limits).map_err(|e| EffectCodecError::DecodeFailed(format!("{e:?}")))?;
        let fields = expect_record(&value, RESPONSE_RECORD_LABEL, 3)?;
        let schema = expect_string(&fields[0], "response.schema")?;
        if schema != EFFECT_RESPONSE_SCHEMA {
            return Err(EffectCodecError::InvalidEnvelope(format!("unsupported response schema '{schema}'")));
        }
        let tag = expect_string(&fields[1], "response.tag")?;
        let args = expect_sequence(&fields[2], "response.args")?;
        match tag {
            "kv-miss" => {
                expect_arity(args, 0, "kv-miss")?;
                Ok(Self::KvValue(None))
            }
            "kv-hit" => {
                expect_arity(args, 1, "kv-hit")?;
                Ok(Self::KvValue(Some(expect_bytes(&args[0], "kv-hit.bytes")?.to_vec())))
            }
            "ack" => {
                expect_arity(args, 0, "ack")?;
                Ok(Self::Ack)
            }
            "dataspace-handle" => {
                expect_arity(args, 1, "dataspace-handle")?;
                Ok(Self::DataspaceHandle(expect_string(&args[0], "dataspace-handle.handle")?.to_string()))
            }
            "blob-bytes" => {
                expect_arity(args, 1, "blob-bytes")?;
                Ok(Self::BlobBytes(expect_bytes(&args[0], "blob-bytes.bytes")?.to_vec()))
            }
            "blob-stored" => {
                expect_arity(args, 1, "blob-stored")?;
                Ok(Self::BlobStored {
                    content_ref: expect_string(&args[0], "blob-stored.content_ref")?.to_string(),
                })
            }
            "denied" => {
                expect_arity(args, 2, "denied")?;
                Ok(Self::Denied {
                    code: expect_string(&args[0], "denied.code")?.to_string(),
                    detail: expect_string(&args[1], "denied.detail")?.to_string(),
                })
            }
            other => Err(EffectCodecError::InvalidEnvelope(format!("unknown response tag '{other}'"))),
        }
    }
}

/// Bounded memory, fuel, and effect-count guard carried by `#![no_std]` guest turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundedGuestGuard {
    fuel_limit: u64,
    fuel_spent: u64,
    memory_limit_bytes: usize,
    memory_used_bytes: usize,
    max_effects: u32,
    effects_used: u32,
}

/// Errors raised when a guest actor breaches its local fuel, memory, or effect ceiling.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuestGuardError {
    FuelExhausted { requested: u64, remaining: u64 },
    MemoryExceeded { requested: usize, remaining: usize },
    EffectLimitExceeded { max_effects: u32 },
}

impl fmt::Display for GuestGuardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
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

impl BoundedGuestGuard {
    /// Creates a guard from an [`EffectBudget`].
    pub const fn from_budget(budget: EffectBudget) -> Self {
        Self {
            fuel_limit: budget.max_fuel,
            fuel_spent: 0,
            memory_limit_bytes: budget.max_memory_bytes,
            memory_used_bytes: 0,
            max_effects: budget.max_effects_per_turn,
            effects_used: 0,
        }
    }

    /// Charges deterministic guest fuel, failing closed on exhaustion or overflow.
    pub fn charge_fuel(&mut self, amount: u64) -> Result<(), GuestGuardError> {
        let remaining = self.fuel_remaining();
        let Some(next) = self.fuel_spent.checked_add(amount) else {
            return Err(GuestGuardError::FuelExhausted {
                requested: amount,
                remaining,
            });
        };
        if next > self.fuel_limit {
            return Err(GuestGuardError::FuelExhausted {
                requested: amount,
                remaining,
            });
        }
        self.fuel_spent = next;
        Ok(())
    }

    /// Reserves bounded scratch memory in the guest turn accounting, failing closed on overflow.
    pub fn reserve_memory(&mut self, bytes: usize) -> Result<(), GuestGuardError> {
        let remaining = self.memory_remaining();
        let Some(next) = self.memory_used_bytes.checked_add(bytes) else {
            return Err(GuestGuardError::MemoryExceeded {
                requested: bytes,
                remaining,
            });
        };
        if next > self.memory_limit_bytes {
            return Err(GuestGuardError::MemoryExceeded {
                requested: bytes,
                remaining,
            });
        }
        self.memory_used_bytes = next;
        Ok(())
    }

    /// Records one outbound effect invocation against the turn ceiling, failing closed on overflow.
    pub fn record_effect(&mut self) -> Result<(), GuestGuardError> {
        let Some(next) = self.effects_used.checked_add(1) else {
            return Err(GuestGuardError::EffectLimitExceeded {
                max_effects: self.max_effects,
            });
        };
        if next > self.max_effects {
            return Err(GuestGuardError::EffectLimitExceeded {
                max_effects: self.max_effects,
            });
        }
        self.effects_used = next;
        Ok(())
    }

    pub const fn fuel_spent(&self) -> u64 {
        self.fuel_spent
    }

    pub const fn fuel_remaining(&self) -> u64 {
        match self.fuel_limit.checked_sub(self.fuel_spent) {
            Some(rem) => rem,
            None => 0,
        }
    }

    pub const fn memory_used(&self) -> usize {
        self.memory_used_bytes
    }

    pub const fn memory_remaining(&self) -> usize {
        match self.memory_limit_bytes.checked_sub(self.memory_used_bytes) {
            Some(rem) => rem,
            None => 0,
        }
    }

    pub const fn effects_used(&self) -> u32 {
        self.effects_used
    }
}

/// Deterministic outcome recorded in an [`EffectAuditReceipt`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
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
    pub payload_bytes: usize,
    pub outcome: EffectAuditOutcome,
    pub receipt_ref: String,
}

impl EffectAuditReceipt {
    /// Encodes the receipt fields (excluding `receipt_ref`) into canonical packed Preserves.
    pub fn canonical_body(&self) -> PackedValue {
        build::record(AUDIT_RECEIPT_RECORD_LABEL, vec![
            build::string(&self.schema),
            build::string(&self.profile_id),
            build::string(&self.actor_id),
            build::u64_value(self.turn),
            build::u64_value(u64::from(self.sequence)),
            build::string(&self.effect_id),
            build::string(self.capability.map_or("undeclared", EffectCapability::as_str)),
            build::string(&self.request_ref),
            build::string(self.response_ref.as_deref().unwrap_or("none")),
            build::u64_value(self.fuel_charged),
            build::u64_value(self.payload_bytes as u64),
            build::string(self.outcome.as_str()),
        ])
    }
}

/// Fail-closed dispatch error returned by [`TypedEffectDispatcher`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectDispatchError {
    InvalidBudget(&'static str),
    Codec(EffectCodecError),
    UndeclaredEffect {
        effect_id: String,
    },
    CapabilityDenied {
        actor_id: String,
        capability: EffectCapability,
    },
    PayloadLimitExceeded {
        observed: usize,
        limit: usize,
    },
    EffectCountExceeded {
        observed: u32,
        limit: u32,
    },
    FuelExhausted {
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
    GuestGuard(GuestGuardError),
}

impl fmt::Display for EffectDispatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidBudget(msg) => write!(f, "invalid effect budget: {msg}"),
            Self::Codec(err) => write!(f, "effect codec error: {err}"),
            Self::UndeclaredEffect { effect_id } => {
                write!(f, "undeclared effect '{effect_id}' denied fail-closed")
            }
            Self::CapabilityDenied { actor_id, capability } => {
                write!(f, "actor '{actor_id}' lacks required capability '{capability}'")
            }
            Self::PayloadLimitExceeded { observed, limit } => {
                write!(f, "effect payload {observed} bytes exceeds ceiling {limit}")
            }
            Self::EffectCountExceeded { observed, limit } => {
                write!(f, "effect count {observed} exceeds turn limit {limit}")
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

/// Host backend port executing already-authorized, within-budget typed effects.
pub trait EffectBackend {
    fn execute_effect(&mut self, actor_id: &str, request: &EffectRequest) -> Result<EffectResponse, String>;
}

/// Capability-gated host dispatcher for `molten.wasm.component.effects.v1`.
pub struct TypedEffectDispatcher<B: EffectBackend> {
    actor_id: String,
    turn: u64,
    allowlist: ActorCapabilityAllowlist,
    budget: EffectBudget,
    fuel_spent: u64,
    effects_dispatched: u32,
    next_sequence: u32,
    receipts: Vec<EffectAuditReceipt>,
    backend: B,
}

struct ReceiptRecordInput {
    effect_id: String,
    capability: Option<EffectCapability>,
    request_ref: String,
    response_ref: Option<String>,
    fuel_charged: u64,
    payload_bytes: usize,
    outcome: EffectAuditOutcome,
}

impl<B: EffectBackend> TypedEffectDispatcher<B> {
    /// Constructs a new dispatcher after validating `budget` fail-closed.
    pub fn new(
        actor_id: impl Into<String>,
        turn: u64,
        allowlist: ActorCapabilityAllowlist,
        budget: EffectBudget,
        backend: B,
    ) -> Result<Self, EffectDispatchError> {
        budget.validate()?;
        Ok(Self {
            actor_id: actor_id.into(),
            turn,
            allowlist,
            budget,
            fuel_spent: 0,
            effects_dispatched: 0,
            next_sequence: 0,
            receipts: Vec::new(),
            backend,
        })
    }

    /// Dispatches one typed [`EffectRequest`] through capability, payload, count, and fuel gates.
    pub fn dispatch(&mut self, request: EffectRequest) -> Result<EffectResponse, EffectDispatchError> {
        let encoded_request = request.encode_canonical();
        let request_ref = crate::refs::content_ref(&encoded_request);
        let payload_bytes = encoded_request.len();
        let effect_id = request.effect_id().to_string();

        let Some(capability) = request.required_capability() else {
            self.record_receipt(ReceiptRecordInput {
                effect_id: effect_id.clone(),
                capability: None,
                request_ref,
                response_ref: None,
                fuel_charged: 0,
                payload_bytes,
                outcome: EffectAuditOutcome::DeniedUndeclared,
            });
            return Err(EffectDispatchError::UndeclaredEffect { effect_id });
        };

        if !self.allowlist.allows(capability) {
            self.record_receipt(ReceiptRecordInput {
                effect_id,
                capability: Some(capability),
                request_ref,
                response_ref: None,
                fuel_charged: 0,
                payload_bytes,
                outcome: EffectAuditOutcome::DeniedCapability,
            });
            return Err(EffectDispatchError::CapabilityDenied {
                actor_id: self.actor_id.clone(),
                capability,
            });
        }

        if payload_bytes > self.budget.max_payload_bytes {
            self.record_receipt(ReceiptRecordInput {
                effect_id,
                capability: Some(capability),
                request_ref,
                response_ref: None,
                fuel_charged: 0,
                payload_bytes,
                outcome: EffectAuditOutcome::DeniedPayloadLimit,
            });
            return Err(EffectDispatchError::PayloadLimitExceeded {
                observed: payload_bytes,
                limit: self.budget.max_payload_bytes,
            });
        }

        let Some(next_effects) = self.effects_dispatched.checked_add(1) else {
            self.record_receipt(ReceiptRecordInput {
                effect_id,
                capability: Some(capability),
                request_ref,
                response_ref: None,
                fuel_charged: 0,
                payload_bytes,
                outcome: EffectAuditOutcome::DeniedEffectCount,
            });
            return Err(EffectDispatchError::EffectCountExceeded {
                observed: u32::MAX,
                limit: self.budget.max_effects_per_turn,
            });
        };
        if next_effects > self.budget.max_effects_per_turn {
            self.record_receipt(ReceiptRecordInput {
                effect_id,
                capability: Some(capability),
                request_ref,
                response_ref: None,
                fuel_charged: 0,
                payload_bytes,
                outcome: EffectAuditOutcome::DeniedEffectCount,
            });
            return Err(EffectDispatchError::EffectCountExceeded {
                observed: next_effects,
                limit: self.budget.max_effects_per_turn,
            });
        }

        let payload_fuel = (payload_bytes as u64).div_ceil(64);
        let fuel_remaining = self.fuel_remaining();
        let Some(fuel_cost) = self.budget.fuel_per_effect.checked_add(payload_fuel) else {
            self.record_receipt(ReceiptRecordInput {
                effect_id,
                capability: Some(capability),
                request_ref,
                response_ref: None,
                fuel_charged: 0,
                payload_bytes,
                outcome: EffectAuditOutcome::DeniedFuelExhausted,
            });
            return Err(EffectDispatchError::FuelExhausted {
                requested: u64::MAX,
                remaining: fuel_remaining,
            });
        };
        let Some(next_fuel_spent) = self.fuel_spent.checked_add(fuel_cost) else {
            self.record_receipt(ReceiptRecordInput {
                effect_id,
                capability: Some(capability),
                request_ref,
                response_ref: None,
                fuel_charged: 0,
                payload_bytes,
                outcome: EffectAuditOutcome::DeniedFuelExhausted,
            });
            return Err(EffectDispatchError::FuelExhausted {
                requested: fuel_cost,
                remaining: fuel_remaining,
            });
        };
        if next_fuel_spent > self.budget.max_fuel {
            self.record_receipt(ReceiptRecordInput {
                effect_id,
                capability: Some(capability),
                request_ref,
                response_ref: None,
                fuel_charged: 0,
                payload_bytes,
                outcome: EffectAuditOutcome::DeniedFuelExhausted,
            });
            return Err(EffectDispatchError::FuelExhausted {
                requested: fuel_cost,
                remaining: fuel_remaining,
            });
        }

        self.fuel_spent = next_fuel_spent;
        self.effects_dispatched = next_effects;

        match self.backend.execute_effect(&self.actor_id, &request) {
            Ok(response) => {
                let encoded_response = response.encode_canonical();
                if encoded_response.len() > self.budget.max_payload_bytes {
                    self.record_receipt(ReceiptRecordInput {
                        effect_id,
                        capability: Some(capability),
                        request_ref,
                        response_ref: None,
                        fuel_charged: fuel_cost,
                        payload_bytes: encoded_response.len(),
                        outcome: EffectAuditOutcome::DeniedPayloadLimit,
                    });
                    return Err(EffectDispatchError::PayloadLimitExceeded {
                        observed: encoded_response.len(),
                        limit: self.budget.max_payload_bytes,
                    });
                }
                let response_ref = crate::refs::content_ref(&encoded_response);
                self.record_receipt(ReceiptRecordInput {
                    effect_id,
                    capability: Some(capability),
                    request_ref,
                    response_ref: Some(response_ref),
                    fuel_charged: fuel_cost,
                    payload_bytes,
                    outcome: EffectAuditOutcome::Allowed,
                });
                Ok(response)
            }
            Err(detail) => {
                self.record_receipt(ReceiptRecordInput {
                    effect_id: effect_id.clone(),
                    capability: Some(capability),
                    request_ref,
                    response_ref: None,
                    fuel_charged: fuel_cost,
                    payload_bytes,
                    outcome: EffectAuditOutcome::DeniedBackendFailure,
                });
                Err(EffectDispatchError::BackendFailure { effect_id, detail })
            }
        }
    }

    /// Decodes a canonical wire request, dispatches it, and encodes the canonical wire response.
    pub fn dispatch_wire(&mut self, request_bytes: &[u8]) -> Result<Vec<u8>, EffectDispatchError> {
        let request = EffectRequest::decode_canonical(request_bytes, self.budget.max_payload_bytes)
            .map_err(EffectDispatchError::Codec)?;
        let response = self.dispatch(request)?;
        Ok(response.encode_canonical())
    }

    pub fn actor_id(&self) -> &str {
        &self.actor_id
    }

    pub const fn turn(&self) -> u64 {
        self.turn
    }

    pub const fn budget(&self) -> EffectBudget {
        self.budget
    }

    pub const fn fuel_spent(&self) -> u64 {
        self.fuel_spent
    }

    pub const fn fuel_remaining(&self) -> u64 {
        match self.budget.max_fuel.checked_sub(self.fuel_spent) {
            Some(rem) => rem,
            None => 0,
        }
    }

    pub const fn effects_dispatched(&self) -> u32 {
        self.effects_dispatched
    }

    pub fn receipts(&self) -> &[EffectAuditReceipt] {
        &self.receipts
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    fn record_receipt(&mut self, input: ReceiptRecordInput) {
        let sequence = self.next_sequence;
        if let Some(next) = self.next_sequence.checked_add(1) {
            self.next_sequence = next;
        }
        let mut receipt = EffectAuditReceipt {
            schema: EFFECT_AUDIT_RECEIPT_SCHEMA.to_string(),
            profile_id: EFFECT_RUNTIME_PROFILE_ID.to_string(),
            actor_id: self.actor_id.clone(),
            turn: self.turn,
            sequence,
            effect_id: input.effect_id,
            capability: input.capability,
            request_ref: input.request_ref,
            response_ref: input.response_ref,
            fuel_charged: input.fuel_charged,
            payload_bytes: input.payload_bytes,
            outcome: input.outcome,
            receipt_ref: String::new(),
        };
        receipt.receipt_ref = build::canonical_hash(&receipt.canonical_body());
        self.receipts.push(receipt);
    }
}

/// Narrow host bridge consumed by [`GuestContext`].
pub trait GuestEffectHost {
    fn invoke_effect(&mut self, request: EffectRequest) -> Result<EffectResponse, EffectDispatchError>;
}

impl<B: EffectBackend> GuestEffectHost for TypedEffectDispatcher<B> {
    fn invoke_effect(&mut self, request: EffectRequest) -> Result<EffectResponse, EffectDispatchError> {
        self.dispatch(request)
    }
}

/// Ergonomic `#![no_std]` actor turn context wrapping [`BoundedGuestGuard`] and
/// [`GuestEffectHost`].
pub struct GuestContext<'a> {
    actor_id: &'a str,
    turn: u64,
    guard: BoundedGuestGuard,
    host: &'a mut dyn GuestEffectHost,
}

impl<'a> GuestContext<'a> {
    pub fn new(actor_id: &'a str, turn: u64, budget: EffectBudget, host: &'a mut dyn GuestEffectHost) -> Self {
        Self {
            actor_id,
            turn,
            guard: BoundedGuestGuard::from_budget(budget),
            host,
        }
    }

    pub fn actor_id(&self) -> &'a str {
        self.actor_id
    }

    pub const fn turn(&self) -> u64 {
        self.turn
    }

    pub const fn guard(&self) -> &BoundedGuestGuard {
        &self.guard
    }

    pub fn charge_compute(&mut self, fuel: u64) -> Result<(), EffectDispatchError> {
        self.guard.charge_fuel(fuel).map_err(EffectDispatchError::GuestGuard)
    }

    pub fn reserve_scratch(&mut self, bytes: usize) -> Result<(), EffectDispatchError> {
        self.guard.reserve_memory(bytes).map_err(EffectDispatchError::GuestGuard)
    }

    pub fn invoke(&mut self, request: EffectRequest) -> Result<EffectResponse, EffectDispatchError> {
        self.guard.record_effect().map_err(EffectDispatchError::GuestGuard)?;
        self.host.invoke_effect(request)
    }

    pub fn kv_read(&mut self, key: impl Into<String>) -> Result<Option<Vec<u8>>, EffectDispatchError> {
        match self.invoke(EffectRequest::KvRead { key: key.into() })? {
            EffectResponse::KvValue(value) => Ok(value),
            _ => Err(EffectDispatchError::UnexpectedResponse { expected: "KvValue" }),
        }
    }

    pub fn kv_write(&mut self, key: impl Into<String>, value: Vec<u8>) -> Result<(), EffectDispatchError> {
        match self.invoke(EffectRequest::KvWrite { key: key.into(), value })? {
            EffectResponse::Ack => Ok(()),
            _ => Err(EffectDispatchError::UnexpectedResponse { expected: "Ack" }),
        }
    }

    pub fn dataspace_assert(&mut self, assertion: Vec<u8>) -> Result<String, EffectDispatchError> {
        match self.invoke(EffectRequest::DataspaceAssert { assertion })? {
            EffectResponse::DataspaceHandle(handle) => Ok(handle),
            _ => Err(EffectDispatchError::UnexpectedResponse {
                expected: "DataspaceHandle",
            }),
        }
    }

    pub fn dataspace_retract(&mut self, handle: impl Into<String>) -> Result<(), EffectDispatchError> {
        match self.invoke(EffectRequest::DataspaceRetract { handle: handle.into() })? {
            EffectResponse::Ack => Ok(()),
            _ => Err(EffectDispatchError::UnexpectedResponse { expected: "Ack" }),
        }
    }

    pub fn timer_schedule(&mut self, timer_id: impl Into<String>, delay_ticks: u64) -> Result<(), EffectDispatchError> {
        match self.invoke(EffectRequest::TimerSchedule {
            timer_id: timer_id.into(),
            delay_ticks,
        })? {
            EffectResponse::Ack => Ok(()),
            _ => Err(EffectDispatchError::UnexpectedResponse { expected: "Ack" }),
        }
    }

    pub fn blob_get(&mut self, content_ref: impl Into<String>) -> Result<Vec<u8>, EffectDispatchError> {
        match self.invoke(EffectRequest::BlobGet {
            content_ref: content_ref.into(),
        })? {
            EffectResponse::BlobBytes(bytes) => Ok(bytes),
            _ => Err(EffectDispatchError::UnexpectedResponse { expected: "BlobBytes" }),
        }
    }

    pub fn blob_put(&mut self, payload: Vec<u8>) -> Result<String, EffectDispatchError> {
        match self.invoke(EffectRequest::BlobPut { payload })? {
            EffectResponse::BlobStored { content_ref } => Ok(content_ref),
            _ => Err(EffectDispatchError::UnexpectedResponse { expected: "BlobStored" }),
        }
    }

    pub fn emit_telemetry(&mut self, metric: impl Into<String>, value: u64) -> Result<(), EffectDispatchError> {
        match self.invoke(EffectRequest::EmitTelemetry {
            metric: metric.into(),
            value,
        })? {
            EffectResponse::Ack => Ok(()),
            _ => Err(EffectDispatchError::UnexpectedResponse { expected: "Ack" }),
        }
    }
}

/// Ergonomic `#![no_std]` fabric actor contract (<50 LOC per actor).
pub trait FabricActor {
    type State;
    type Input;
    type Output;
    type Error;

    fn actor_name(&self) -> &'static str;

    fn required_capabilities(&self) -> &'static [EffectCapability];

    fn handle_turn(
        &mut self,
        state: &mut Self::State,
        input: Self::Input,
        ctx: &mut GuestContext<'_>,
    ) -> Result<Self::Output, Self::Error>;
}

/// Summary returned by [`run_actor_turn`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorTurnOutcome<O> {
    pub output: O,
    pub guest_fuel_spent: u64,
    pub host_fuel_spent: u64,
    pub guest_memory_used: usize,
    pub effects_dispatched: u32,
}

/// Executes one bounded turn of `actor` against a capability-gated [`TypedEffectDispatcher`].
pub fn run_actor_turn<A, B>(
    actor: &mut A,
    state: &mut A::State,
    input: A::Input,
    dispatcher: &mut TypedEffectDispatcher<B>,
) -> Result<ActorTurnOutcome<A::Output>, A::Error>
where
    A: FabricActor,
    B: EffectBackend,
{
    let actor_id = dispatcher.actor_id().to_string();
    let turn = dispatcher.turn();
    let budget = dispatcher.budget();
    let mut ctx = GuestContext::new(&actor_id, turn, budget, dispatcher);
    let output = actor.handle_turn(state, input, &mut ctx)?;
    let guest_fuel_spent = ctx.guard().fuel_spent();
    let guest_memory_used = ctx.guard().memory_used();
    let host_fuel_spent = dispatcher.fuel_spent();
    let effects_dispatched = dispatcher.effects_dispatched();
    Ok(ActorTurnOutcome {
        output,
        guest_fuel_spent,
        host_fuel_spent,
        guest_memory_used,
        effects_dispatched,
    })
}

fn expect_record<'a>(
    value: &'a PackedValue,
    expected_label: &str,
    expected_arity: usize,
) -> Result<&'a [PackedValue], EffectCodecError> {
    let PackedValue::Record(rec) = value else {
        return Err(EffectCodecError::InvalidEnvelope("expected Preserves record".to_string()));
    };
    let PackedValue::Symbol(label) = rec.label.as_ref() else {
        return Err(EffectCodecError::InvalidEnvelope("expected symbol record label".to_string()));
    };
    if label != expected_label {
        return Err(EffectCodecError::InvalidEnvelope(format!(
            "expected record label '{expected_label}', got '{label}'"
        )));
    }
    if rec.fields.len() != expected_arity {
        return Err(EffectCodecError::InvalidEnvelope(format!(
            "expected {expected_arity} fields for '{expected_label}', got {}",
            rec.fields.len()
        )));
    }
    Ok(&rec.fields)
}

fn expect_sequence<'a>(value: &'a PackedValue, field: &str) -> Result<&'a [PackedValue], EffectCodecError> {
    match value {
        PackedValue::Sequence(items) => Ok(items),
        _ => Err(EffectCodecError::InvalidEnvelope(format!("expected sequence for {field}"))),
    }
}

fn expect_string<'a>(value: &'a PackedValue, field: &str) -> Result<&'a str, EffectCodecError> {
    match value {
        PackedValue::String(s) => Ok(s.as_str()),
        _ => Err(EffectCodecError::InvalidEnvelope(format!("expected string for {field}"))),
    }
}

fn expect_bytes<'a>(value: &'a PackedValue, field: &str) -> Result<&'a [u8], EffectCodecError> {
    match value {
        PackedValue::ByteString(b) => Ok(b.as_slice()),
        _ => Err(EffectCodecError::InvalidEnvelope(format!("expected byte string for {field}"))),
    }
}

fn expect_u64(value: &PackedValue, field: &str) -> Result<u64, EffectCodecError> {
    match value {
        PackedValue::SignedInteger(n) => {
            let signed = n
                .to_i128()
                .ok_or_else(|| EffectCodecError::InvalidEnvelope(format!("integer overflow for {field}")))?;
            u64::try_from(signed)
                .map_err(|_| EffectCodecError::InvalidEnvelope(format!("expected non-negative u64 for {field}")))
        }
        _ => Err(EffectCodecError::InvalidEnvelope(format!("expected integer for {field}"))),
    }
}

fn expect_arity(args: &[PackedValue], expected: usize, op: &str) -> Result<(), EffectCodecError> {
    if args.len() != expected {
        return Err(EffectCodecError::InvalidEnvelope(format!(
            "effect '{op}' expected {expected} args, got {}",
            args.len()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use alloc::collections::BTreeMap;

    use super::*;

    #[derive(Default)]
    struct InMemoryBackend {
        kv: BTreeMap<String, Vec<u8>>,
        assertions: BTreeMap<String, Vec<u8>>,
        timers: Vec<(String, u64)>,
        blobs: BTreeMap<String, Vec<u8>>,
        telemetry: Vec<(String, u64)>,
        next_handle: u64,
    }

    impl EffectBackend for InMemoryBackend {
        fn execute_effect(&mut self, _actor_id: &str, request: &EffectRequest) -> Result<EffectResponse, String> {
            match request {
                EffectRequest::KvRead { key } => Ok(EffectResponse::KvValue(self.kv.get(key).cloned())),
                EffectRequest::KvWrite { key, value } => {
                    self.kv.insert(key.clone(), value.clone());
                    Ok(EffectResponse::Ack)
                }
                EffectRequest::DataspaceAssert { assertion } => {
                    self.next_handle += 1;
                    let handle = format!("ds-{}", self.next_handle);
                    self.assertions.insert(handle.clone(), assertion.clone());
                    Ok(EffectResponse::DataspaceHandle(handle))
                }
                EffectRequest::DataspaceRetract { handle } => {
                    self.assertions.remove(handle);
                    Ok(EffectResponse::Ack)
                }
                EffectRequest::TimerSchedule { timer_id, delay_ticks } => {
                    self.timers.push((timer_id.clone(), *delay_ticks));
                    Ok(EffectResponse::Ack)
                }
                EffectRequest::BlobGet { content_ref } => self
                    .blobs
                    .get(content_ref)
                    .cloned()
                    .map(EffectResponse::BlobBytes)
                    .ok_or_else(|| "blob-not-found".to_string()),
                EffectRequest::BlobPut { payload } => {
                    let content_ref = crate::refs::content_ref(payload);
                    self.blobs.insert(content_ref.clone(), payload.clone());
                    Ok(EffectResponse::BlobStored { content_ref })
                }
                EffectRequest::EmitTelemetry { metric, value } => {
                    self.telemetry.push((metric.clone(), *value));
                    Ok(EffectResponse::Ack)
                }
                EffectRequest::Unknown { effect_id, .. } => Err(format!("unknown:{effect_id}")),
            }
        }
    }

    /// Reference fabric actor demonstrating <30 LOC using the `#![no_std]` guest SDK.
    struct CounterActor;

    impl FabricActor for CounterActor {
        type State = u64;
        type Input = u64;
        type Output = u64;
        type Error = EffectDispatchError;

        fn actor_name(&self) -> &'static str {
            "counter-actor"
        }

        fn required_capabilities(&self) -> &'static [EffectCapability] {
            &[
                EffectCapability::KvRead,
                EffectCapability::KvWrite,
                EffectCapability::DataspaceAssert,
                EffectCapability::EmitTelemetry,
            ]
        }

        fn handle_turn(
            &mut self,
            state: &mut Self::State,
            delta: Self::Input,
            ctx: &mut GuestContext<'_>,
        ) -> Result<Self::Output, Self::Error> {
            ctx.charge_compute(10)?;
            ctx.reserve_scratch(64)?;
            let prior = ctx.kv_read("count")?.and_then(|b| b.try_into().ok()).map_or(*state, u64::from_le_bytes);
            let next = prior.saturating_add(delta);
            ctx.kv_write("count", next.to_le_bytes().to_vec())?;
            let _handle = ctx.dataspace_assert(next.to_le_bytes().to_vec())?;
            ctx.emit_telemetry("counter.total", next)?;
            *state = next;
            Ok(next)
        }
    }

    #[test]
    fn ergonomic_fabric_actor_runs_under_50_loc_with_deterministic_receipts() {
        let mut actor = CounterActor;
        let allowlist = ActorCapabilityAllowlist::from_capabilities(actor.required_capabilities());
        let mut dispatcher = TypedEffectDispatcher::new(
            "actor-counter-1",
            1,
            allowlist,
            EffectBudget::default(),
            InMemoryBackend::default(),
        )
        .unwrap();
        let mut state = 0u64;

        let outcome = run_actor_turn(&mut actor, &mut state, 7, &mut dispatcher).unwrap();
        assert_eq!(outcome.output, 7);
        assert_eq!(state, 7);
        assert_eq!(outcome.effects_dispatched, 4);
        assert_eq!(outcome.guest_fuel_spent, 10);
        assert_eq!(outcome.guest_memory_used, 64);
        assert_eq!(dispatcher.receipts().len(), 4);
        assert!(dispatcher.receipts().iter().all(|r| r.outcome == EffectAuditOutcome::Allowed));
        assert!(dispatcher.receipts().iter().all(|r| crate::refs::valid_content_ref(&r.receipt_ref)));

        // Identical second run produces identical deterministic receipt digests.
        let mut actor2 = CounterActor;
        let allowlist2 = ActorCapabilityAllowlist::from_capabilities(actor2.required_capabilities());
        let mut dispatcher2 = TypedEffectDispatcher::new(
            "actor-counter-1",
            1,
            allowlist2,
            EffectBudget::default(),
            InMemoryBackend::default(),
        )
        .unwrap();
        let mut state2 = 0u64;
        let _ = run_actor_turn(&mut actor2, &mut state2, 7, &mut dispatcher2).unwrap();
        assert_eq!(dispatcher.receipts(), dispatcher2.receipts());
    }

    #[test]
    fn dispatcher_fails_closed_on_undeclared_and_denied_capabilities() {
        let allowlist = ActorCapabilityAllowlist::from_capabilities(&[EffectCapability::KvRead]);
        let mut dispatcher = TypedEffectDispatcher::new(
            "actor-restricted",
            2,
            allowlist,
            EffectBudget::default(),
            InMemoryBackend::default(),
        )
        .unwrap();

        let denied = dispatcher.dispatch(EffectRequest::KvWrite {
            key: "k".to_string(),
            value: vec![1, 2, 3],
        });
        assert_eq!(
            denied,
            Err(EffectDispatchError::CapabilityDenied {
                actor_id: "actor-restricted".to_string(),
                capability: EffectCapability::KvWrite,
            })
        );

        let undeclared = dispatcher.dispatch(EffectRequest::Unknown {
            effect_id: "ambient.shell.exec".to_string(),
            payload: b"rm -rf /".to_vec(),
        });
        assert_eq!(
            undeclared,
            Err(EffectDispatchError::UndeclaredEffect {
                effect_id: "ambient.shell.exec".to_string(),
            })
        );

        assert_eq!(dispatcher.receipts().len(), 2);
        assert_eq!(dispatcher.receipts()[0].outcome, EffectAuditOutcome::DeniedCapability);
        assert_eq!(dispatcher.receipts()[1].outcome, EffectAuditOutcome::DeniedUndeclared);
        assert!(dispatcher.backend().kv.is_empty());
    }

    #[test]
    fn dispatcher_enforces_payload_count_and_fuel_budgets() {
        let allowlist = ActorCapabilityAllowlist::from_capabilities(&EffectCapability::ALL);
        let budget = EffectBudget {
            max_fuel: 600,
            fuel_per_effect: 250,
            max_payload_bytes: 128,
            max_effects_per_turn: 2,
            max_memory_bytes: 512,
        };
        let mut dispatcher =
            TypedEffectDispatcher::new("actor-budget", 3, allowlist, budget, InMemoryBackend::default()).unwrap();

        // Payload limit denied before consuming count/fuel.
        let oversize = dispatcher.dispatch(EffectRequest::BlobPut {
            payload: vec![0xAA; 256],
        });
        assert!(matches!(oversize, Err(EffectDispatchError::PayloadLimitExceeded { .. })));

        // Two small effects succeed.
        assert!(
            dispatcher
                .dispatch(EffectRequest::EmitTelemetry {
                    metric: "m".into(),
                    value: 1
                })
                .is_ok()
        );
        assert!(
            dispatcher
                .dispatch(EffectRequest::TimerSchedule {
                    timer_id: "t".into(),
                    delay_ticks: 5
                })
                .is_ok()
        );

        // Third effect breaches max_effects_per_turn.
        let over_count = dispatcher.dispatch(EffectRequest::KvRead { key: "k".into() });
        assert!(matches!(over_count, Err(EffectDispatchError::EffectCountExceeded { observed: 3, limit: 2 })));

        // Fuel exhaustion test on fresh dispatcher.
        let tight_fuel = EffectBudget {
            max_fuel: 300,
            fuel_per_effect: 250,
            max_payload_bytes: 512,
            max_effects_per_turn: 10,
            max_memory_bytes: 512,
        };
        let mut d2 = TypedEffectDispatcher::new(
            "actor-fuel",
            4,
            ActorCapabilityAllowlist::from_capabilities(&EffectCapability::ALL),
            tight_fuel,
            InMemoryBackend::default(),
        )
        .unwrap();
        assert!(d2.dispatch(EffectRequest::KvRead { key: "a".into() }).is_ok());
        let fuel_err = d2.dispatch(EffectRequest::KvRead { key: "b".into() });
        assert!(matches!(fuel_err, Err(EffectDispatchError::FuelExhausted { .. })));
    }

    #[test]
    fn canonical_wire_codec_roundtrips_all_effect_variants_and_rejects_unknown_on_dispatch() {
        let requests = [
            EffectRequest::KvRead { key: "alpha".into() },
            EffectRequest::KvWrite {
                key: "alpha".into(),
                value: vec![1, 2, 3],
            },
            EffectRequest::DataspaceAssert { assertion: vec![9, 8] },
            EffectRequest::DataspaceRetract { handle: "ds-1".into() },
            EffectRequest::TimerSchedule {
                timer_id: "retry".into(),
                delay_ticks: 42,
            },
            EffectRequest::BlobGet {
                content_ref: crate::refs::content_ref(b"hi"),
            },
            EffectRequest::BlobPut {
                payload: b"hello".to_vec(),
            },
            EffectRequest::EmitTelemetry {
                metric: "ops".into(),
                value: 99,
            },
        ];
        for req in &requests {
            let wire = req.encode_canonical();
            let decoded = EffectRequest::decode_canonical(&wire, DEFAULT_MAX_EFFECT_PAYLOAD_BYTES).unwrap();
            assert_eq!(&decoded, req);
        }

        let mut dispatcher = TypedEffectDispatcher::new(
            "actor-wire",
            5,
            ActorCapabilityAllowlist::from_capabilities(&EffectCapability::ALL),
            EffectBudget::default(),
            InMemoryBackend::default(),
        )
        .unwrap();
        let put_wire = EffectRequest::BlobPut {
            payload: b"aspen".to_vec(),
        }
        .encode_canonical();
        let resp_wire = dispatcher.dispatch_wire(&put_wire).unwrap();
        let decoded_resp = EffectResponse::decode_canonical(&resp_wire, DEFAULT_MAX_EFFECT_PAYLOAD_BYTES).unwrap();
        let expected_ref = crate::refs::content_ref(b"aspen");
        assert_eq!(decoded_resp, EffectResponse::BlobStored {
            content_ref: expected_ref.clone()
        });

        let get_wire = EffectRequest::BlobGet {
            content_ref: expected_ref,
        }
        .encode_canonical();
        let get_resp_wire = dispatcher.dispatch_wire(&get_wire).unwrap();
        let decoded_get = EffectResponse::decode_canonical(&get_resp_wire, DEFAULT_MAX_EFFECT_PAYLOAD_BYTES).unwrap();
        assert_eq!(decoded_get, EffectResponse::BlobBytes(b"aspen".to_vec()));

        // Wire-encoded unknown effect still fails closed!
        let bad_wire = EffectRequest::Unknown {
            effect_id: "net.raw_socket".into(),
            payload: vec![1],
        }
        .encode_canonical();
        assert!(matches!(dispatcher.dispatch_wire(&bad_wire), Err(EffectDispatchError::UndeclaredEffect { .. })));
    }

    #[test]
    fn fuel_cost_overflow_fails_closed_as_fuel_exhausted() {
        let budget = EffectBudget {
            max_fuel: u64::MAX,
            fuel_per_effect: u64::MAX,
            max_payload_bytes: 1024,
            max_effects_per_turn: 4,
            max_memory_bytes: 1024,
        };
        let mut dispatcher = TypedEffectDispatcher::new(
            "actor-overflow",
            9,
            ActorCapabilityAllowlist::from_capabilities(&[EffectCapability::KvRead]),
            budget,
            InMemoryBackend::default(),
        )
        .unwrap();
        let err = dispatcher.dispatch(EffectRequest::KvRead { key: "k".into() }).unwrap_err();
        assert!(matches!(err, EffectDispatchError::FuelExhausted { .. }));
        assert_eq!(dispatcher.effects_dispatched(), 0);
        assert_eq!(dispatcher.fuel_spent(), 0);
        assert_eq!(dispatcher.receipts().len(), 1);
        assert_eq!(dispatcher.receipts()[0].outcome, EffectAuditOutcome::DeniedFuelExhausted);

        let mut guard = BoundedGuestGuard::from_budget(budget);
        guard.charge_fuel(u64::MAX).unwrap();
        assert!(matches!(guard.charge_fuel(1), Err(GuestGuardError::FuelExhausted { .. })));
    }
}

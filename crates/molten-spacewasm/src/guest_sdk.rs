//! Ergonomic Guest Actor SDK and capability-gated typed WIT effect dispatcher
//! for `molten-spacewasm` (`molten.wasm.component.effects.v1`).
//!
//! Bridges the `<50 LOC` [`FabricActor`] programming model and [`TypedEffectDispatcher`]
//! directly into SpaceWasm's canonical Preserves hostcall rail and
//! [`crate::authority::EffectPort`].

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fmt;

use preserves::IOValue;

use super::authority;
use super::continuation;
use super::host;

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

const REQUEST_LABEL: &str = "component-effect-request-v1";
const RESPONSE_LABEL: &str = "component-effect-response-v1";
const AUDIT_LABEL: &str = "component-effect-audit-receipt-v1";

/// Explicit closed set of actor effect capabilities enforced fail-closed by
/// [`TypedEffectDispatcher`].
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

impl fmt::Display for EffectCapability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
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
        if self.max_fuel == 0
            || self.fuel_per_effect == 0
            || self.fuel_per_effect > self.max_fuel
            || self.max_payload_bytes == 0
            || self.max_effects_per_turn == 0
            || self.max_memory_bytes == 0
        {
            return Err(EffectDispatchError::InvalidBudget);
        }
        Ok(())
    }
}

/// Typed WIT effect request envelope encoded as canonical Preserves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectRequest {
    KvRead { key: String },
    KvWrite { key: String, value: Vec<u8> },
    DataspaceAssert { assertion: Vec<u8> },
    DataspaceRetract { handle: String },
    TimerSchedule { timer_id: String, delay_ticks: u64 },
    BlobGet { content_ref: String },
    BlobPut { payload: Vec<u8> },
    EmitTelemetry { metric: String, value: u64 },
    Unknown { effect_id: String, payload: Vec<u8> },
}

impl EffectRequest {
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

    pub fn to_iovalue(&self) -> IOValue {
        let args = match self {
            Self::KvRead { key } => vec![molten_preserves_shell::string(key)],
            Self::KvWrite { key, value } => vec![molten_preserves_shell::string(key), IOValue::bytes(value.clone())],
            Self::DataspaceAssert { assertion } => vec![IOValue::bytes(assertion.clone())],
            Self::DataspaceRetract { handle } => vec![molten_preserves_shell::string(handle)],
            Self::TimerSchedule { timer_id, delay_ticks } => vec![
                molten_preserves_shell::string(timer_id),
                molten_preserves_shell::u64_value(*delay_ticks),
            ],
            Self::BlobGet { content_ref } => vec![molten_preserves_shell::string(content_ref)],
            Self::BlobPut { payload } => vec![IOValue::bytes(payload.clone())],
            Self::EmitTelemetry { metric, value } => vec![
                molten_preserves_shell::string(metric),
                molten_preserves_shell::u64_value(*value),
            ],
            Self::Unknown { payload, .. } => vec![IOValue::bytes(payload.clone())],
        };
        molten_preserves_shell::record(REQUEST_LABEL, vec![
            molten_preserves_shell::string(EFFECT_REQUEST_SCHEMA),
            molten_preserves_shell::string(self.effect_id()),
            molten_preserves_shell::sequence(args),
        ])
    }

    pub fn encode_canonical(&self) -> Result<Vec<u8>, EffectDispatchError> {
        molten_preserves_shell::canonical_bytes(&self.to_iovalue())
            .map_err(|e| EffectDispatchError::Codec(e.to_string()))
    }

    pub fn decode_canonical(bytes: &[u8], max_bytes: usize) -> Result<Self, EffectDispatchError> {
        if bytes.len() > max_bytes {
            return Err(EffectDispatchError::PayloadLimitExceeded {
                observed: bytes.len(),
                limit: max_bytes,
            });
        }
        let value = molten_preserves_shell::parse_canonical_bytes(bytes)
            .map_err(|e| EffectDispatchError::Codec(e.to_string()))?;
        let fields = value
            .collect_simple_record(REQUEST_LABEL, Some(3))
            .ok_or_else(|| EffectDispatchError::Codec("expected component-effect-request-v1 record".into()))?;
        let schema = fields[0]
            .as_string()
            .ok_or_else(|| EffectDispatchError::Codec("missing request schema string".into()))?;
        if schema.as_ref() != EFFECT_REQUEST_SCHEMA {
            return Err(EffectDispatchError::Codec(format!("unsupported schema '{schema}'")));
        }
        let effect_id =
            fields[1].as_string().ok_or_else(|| EffectDispatchError::Codec("missing effect_id string".into()))?;
        let args: Vec<_> = fields[2]
            .as_sequence()
            .ok_or_else(|| EffectDispatchError::Codec("missing request args sequence".into()))?
            .collect();
        decode_request_args(effect_id.as_ref(), &args)
    }
}

fn decode_request_args(
    effect_id: &str,
    args: &[preserves::Value<IOValue>],
) -> Result<EffectRequest, EffectDispatchError> {
    match effect_id {
        "kv.read" => Ok(EffectRequest::KvRead {
            key: arg_string(args, 0, 1, "kv.read")?,
        }),
        "kv.write" => {
            check_arity(args, 2, "kv.write")?;
            Ok(EffectRequest::KvWrite {
                key: arg_string_at(args, 0, "kv.write.key")?,
                value: arg_bytes_at(args, 1, "kv.write.value")?,
            })
        }
        "dataspace.assert" => {
            check_arity(args, 1, "dataspace.assert")?;
            Ok(EffectRequest::DataspaceAssert {
                assertion: arg_bytes_at(args, 0, "dataspace.assert.assertion")?,
            })
        }
        "dataspace.retract" => Ok(EffectRequest::DataspaceRetract {
            handle: arg_string(args, 0, 1, "dataspace.retract")?,
        }),
        "timer.schedule" => {
            check_arity(args, 2, "timer.schedule")?;
            Ok(EffectRequest::TimerSchedule {
                timer_id: arg_string_at(args, 0, "timer.schedule.timer_id")?,
                delay_ticks: arg_u64_at(args, 1, "timer.schedule.delay_ticks")?,
            })
        }
        "blob.get" => Ok(EffectRequest::BlobGet {
            content_ref: arg_string(args, 0, 1, "blob.get")?,
        }),
        "blob.put" => {
            check_arity(args, 1, "blob.put")?;
            Ok(EffectRequest::BlobPut {
                payload: arg_bytes_at(args, 0, "blob.put.payload")?,
            })
        }
        "telemetry.emit" => {
            check_arity(args, 2, "telemetry.emit")?;
            Ok(EffectRequest::EmitTelemetry {
                metric: arg_string_at(args, 0, "telemetry.emit.metric")?,
                value: arg_u64_at(args, 1, "telemetry.emit.value")?,
            })
        }
        other => {
            let payload = args.first().and_then(|v| v.as_bytestring().map(|b| b.to_vec())).unwrap_or_default();
            Ok(EffectRequest::Unknown {
                effect_id: other.to_string(),
                payload,
            })
        }
    }
}

/// Typed WIT effect response envelope encoded as canonical Preserves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectResponse {
    KvValue(Option<Vec<u8>>),
    Ack,
    DataspaceHandle(String),
    BlobBytes(Vec<u8>),
    BlobStored { content_ref: String },
}

impl EffectResponse {
    pub fn to_iovalue(&self) -> IOValue {
        let (tag, payload) = match self {
            Self::KvValue(None) => ("kv-miss", Vec::new()),
            Self::KvValue(Some(bytes)) => ("kv-hit", vec![IOValue::bytes(bytes.clone())]),
            Self::Ack => ("ack", Vec::new()),
            Self::DataspaceHandle(handle) => ("dataspace-handle", vec![molten_preserves_shell::string(handle)]),
            Self::BlobBytes(bytes) => ("blob-bytes", vec![IOValue::bytes(bytes.clone())]),
            Self::BlobStored { content_ref } => ("blob-stored", vec![molten_preserves_shell::string(content_ref)]),
        };
        molten_preserves_shell::record(RESPONSE_LABEL, vec![
            molten_preserves_shell::string(EFFECT_RESPONSE_SCHEMA),
            molten_preserves_shell::string(tag),
            molten_preserves_shell::sequence(payload),
        ])
    }

    pub fn encode_canonical(&self) -> Result<Vec<u8>, EffectDispatchError> {
        molten_preserves_shell::canonical_bytes(&self.to_iovalue())
            .map_err(|e| EffectDispatchError::Codec(e.to_string()))
    }

    pub fn decode_canonical(bytes: &[u8], max_bytes: usize) -> Result<Self, EffectDispatchError> {
        if bytes.len() > max_bytes {
            return Err(EffectDispatchError::PayloadLimitExceeded {
                observed: bytes.len(),
                limit: max_bytes,
            });
        }
        let value = molten_preserves_shell::parse_canonical_bytes(bytes)
            .map_err(|e| EffectDispatchError::Codec(e.to_string()))?;
        let fields = value
            .collect_simple_record(RESPONSE_LABEL, Some(3))
            .ok_or_else(|| EffectDispatchError::Codec("expected component-effect-response-v1 record".into()))?;
        let schema =
            fields[0].as_string().ok_or_else(|| EffectDispatchError::Codec("missing response schema".into()))?;
        if schema.as_ref() != EFFECT_RESPONSE_SCHEMA {
            return Err(EffectDispatchError::Codec(format!("unsupported response schema '{schema}'")));
        }
        let tag = fields[1].as_string().ok_or_else(|| EffectDispatchError::Codec("missing response tag".into()))?;
        let args_vec: Vec<_> = fields[2]
            .as_sequence()
            .ok_or_else(|| EffectDispatchError::Codec("missing response args".into()))?
            .collect();
        let args = args_vec.as_slice();
        match tag.as_ref() {
            "kv-miss" => {
                check_arity(args, 0, "kv-miss")?;
                Ok(Self::KvValue(None))
            }
            "kv-hit" => {
                check_arity(args, 1, "kv-hit")?;
                Ok(Self::KvValue(Some(arg_bytes_at(args, 0, "kv-hit.bytes")?)))
            }
            "ack" => {
                check_arity(args, 0, "ack")?;
                Ok(Self::Ack)
            }
            "dataspace-handle" => Ok(Self::DataspaceHandle(arg_string(args, 0, 1, "dataspace-handle")?)),
            "blob-bytes" => {
                check_arity(args, 1, "blob-bytes")?;
                Ok(Self::BlobBytes(arg_bytes_at(args, 0, "blob-bytes.bytes")?))
            }
            "blob-stored" => Ok(Self::BlobStored {
                content_ref: arg_string(args, 0, 1, "blob-stored")?,
            }),
            other => Err(EffectDispatchError::Codec(format!("unknown response tag '{other}'"))),
        }
    }
}

/// Deterministic outcome recorded in [`EffectAuditReceipt`].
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
    pub payload_bytes: usize,
    pub outcome: EffectAuditOutcome,
    pub receipt_ref: String,
}

/// Fail-closed dispatch error for the SpaceWasm typed effect runtime.
#[derive(Clone, Debug, PartialEq, Eq)]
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
    MemoryExceeded {
        requested: usize,
        remaining: usize,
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
    pub fn into_spacewasm_failure(self) -> continuation::Failure {
        match self {
            Self::UndeclaredEffect { effect_id } => {
                continuation::Failure::Denied(format!("undeclared-effect:{effect_id}"))
            }
            Self::CapabilityDenied { capability, .. } => {
                continuation::Failure::Denied(format!("capability-denied:{}", capability.as_str()))
            }
            Self::PayloadLimitExceeded { .. } | Self::MemoryExceeded { .. } => continuation::Failure::Memory,
            Self::EffectCountExceeded { .. } => continuation::Failure::Denied("effect-count-exceeded".into()),
            Self::FuelExhausted { .. } => continuation::Failure::TotalFuel,
            Self::Codec(msg) => continuation::Failure::Trap(format!("effect-codec:{msg}")),
            Self::InvalidBudget => continuation::Failure::Proof("invalid-effect-budget".into()),
            Self::BackendFailure { effect_id, detail } => {
                continuation::Failure::Harness(format!("effect-backend:{effect_id}:{detail}"))
            }
            Self::UnexpectedResponse { expected } => {
                continuation::Failure::Trap(format!("unexpected-response:{expected}"))
            }
        }
    }
}

/// Backend port executing authorized typed effects for SpaceWasm actors.
pub trait EffectBackend {
    fn execute_effect(&mut self, actor_id: &str, request: &EffectRequest) -> Result<EffectResponse, String>;
}

/// Capability-gated typed effect host dispatcher for SpaceWasm
/// (`molten.wasm.component.effects.v1`).
pub struct TypedEffectDispatcher<B: EffectBackend> {
    actor_id: String,
    turn: u64,
    allowlist: BTreeSet<EffectCapability>,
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
    pub fn new(
        actor_id: impl Into<String>,
        turn: u64,
        allowed: &[EffectCapability],
        budget: EffectBudget,
        backend: B,
    ) -> Result<Self, EffectDispatchError> {
        budget.validate()?;
        let allowlist = allowed.iter().copied().collect();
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

    pub fn dispatch(&mut self, request: EffectRequest) -> Result<EffectResponse, EffectDispatchError> {
        let encoded_request = request.encode_canonical()?;
        let request_ref = molten_preserves_shell::content_ref_from_bytes(&encoded_request);
        let payload_bytes = encoded_request.len();
        let effect_id = request.effect_id().to_string();

        let Some(capability) = request.required_capability() else {
            self.push_receipt(ReceiptRecordInput {
                effect_id: effect_id.clone(),
                capability: None,
                request_ref,
                response_ref: None,
                fuel_charged: 0,
                payload_bytes,
                outcome: EffectAuditOutcome::DeniedUndeclared,
            })?;
            return Err(EffectDispatchError::UndeclaredEffect { effect_id });
        };

        if !self.allowlist.contains(&capability) {
            self.push_receipt(ReceiptRecordInput {
                effect_id,
                capability: Some(capability),
                request_ref,
                response_ref: None,
                fuel_charged: 0,
                payload_bytes,
                outcome: EffectAuditOutcome::DeniedCapability,
            })?;
            return Err(EffectDispatchError::CapabilityDenied {
                actor_id: self.actor_id.clone(),
                capability,
            });
        }

        if payload_bytes > self.budget.max_payload_bytes {
            self.push_receipt(ReceiptRecordInput {
                effect_id,
                capability: Some(capability),
                request_ref,
                response_ref: None,
                fuel_charged: 0,
                payload_bytes,
                outcome: EffectAuditOutcome::DeniedPayloadLimit,
            })?;
            return Err(EffectDispatchError::PayloadLimitExceeded {
                observed: payload_bytes,
                limit: self.budget.max_payload_bytes,
            });
        }

        let Some(next_effects) = self.effects_dispatched.checked_add(1) else {
            self.push_receipt(ReceiptRecordInput {
                effect_id,
                capability: Some(capability),
                request_ref,
                response_ref: None,
                fuel_charged: 0,
                payload_bytes,
                outcome: EffectAuditOutcome::DeniedEffectCount,
            })?;
            return Err(EffectDispatchError::EffectCountExceeded {
                observed: u32::MAX,
                limit: self.budget.max_effects_per_turn,
            });
        };
        if next_effects > self.budget.max_effects_per_turn {
            self.push_receipt(ReceiptRecordInput {
                effect_id,
                capability: Some(capability),
                request_ref,
                response_ref: None,
                fuel_charged: 0,
                payload_bytes,
                outcome: EffectAuditOutcome::DeniedEffectCount,
            })?;
            return Err(EffectDispatchError::EffectCountExceeded {
                observed: next_effects,
                limit: self.budget.max_effects_per_turn,
            });
        }

        let payload_fuel = (payload_bytes as u64).div_ceil(64);
        let fuel_remaining = self.fuel_remaining();
        let Some(fuel_cost) = self.budget.fuel_per_effect.checked_add(payload_fuel) else {
            self.push_receipt(ReceiptRecordInput {
                effect_id,
                capability: Some(capability),
                request_ref,
                response_ref: None,
                fuel_charged: 0,
                payload_bytes,
                outcome: EffectAuditOutcome::DeniedFuelExhausted,
            })?;
            return Err(EffectDispatchError::FuelExhausted {
                requested: u64::MAX,
                remaining: fuel_remaining,
            });
        };
        let Some(next_fuel_spent) = self.fuel_spent.checked_add(fuel_cost) else {
            self.push_receipt(ReceiptRecordInput {
                effect_id,
                capability: Some(capability),
                request_ref,
                response_ref: None,
                fuel_charged: 0,
                payload_bytes,
                outcome: EffectAuditOutcome::DeniedFuelExhausted,
            })?;
            return Err(EffectDispatchError::FuelExhausted {
                requested: fuel_cost,
                remaining: fuel_remaining,
            });
        };
        if next_fuel_spent > self.budget.max_fuel {
            self.push_receipt(ReceiptRecordInput {
                effect_id,
                capability: Some(capability),
                request_ref,
                response_ref: None,
                fuel_charged: 0,
                payload_bytes,
                outcome: EffectAuditOutcome::DeniedFuelExhausted,
            })?;
            return Err(EffectDispatchError::FuelExhausted {
                requested: fuel_cost,
                remaining: fuel_remaining,
            });
        }

        self.fuel_spent = next_fuel_spent;
        self.effects_dispatched = next_effects;

        match self.backend.execute_effect(&self.actor_id, &request) {
            Ok(response) => {
                let encoded_resp = response.encode_canonical()?;
                if encoded_resp.len() > self.budget.max_payload_bytes {
                    self.push_receipt(ReceiptRecordInput {
                        effect_id,
                        capability: Some(capability),
                        request_ref,
                        response_ref: None,
                        fuel_charged: fuel_cost,
                        payload_bytes: encoded_resp.len(),
                        outcome: EffectAuditOutcome::DeniedPayloadLimit,
                    })?;
                    return Err(EffectDispatchError::PayloadLimitExceeded {
                        observed: encoded_resp.len(),
                        limit: self.budget.max_payload_bytes,
                    });
                }
                let response_ref = molten_preserves_shell::content_ref_from_bytes(&encoded_resp);
                self.push_receipt(ReceiptRecordInput {
                    effect_id,
                    capability: Some(capability),
                    request_ref,
                    response_ref: Some(response_ref),
                    fuel_charged: fuel_cost,
                    payload_bytes,
                    outcome: EffectAuditOutcome::Allowed,
                })?;
                Ok(response)
            }
            Err(detail) => {
                self.push_receipt(ReceiptRecordInput {
                    effect_id: effect_id.clone(),
                    capability: Some(capability),
                    request_ref,
                    response_ref: None,
                    fuel_charged: fuel_cost,
                    payload_bytes,
                    outcome: EffectAuditOutcome::DeniedBackendFailure,
                })?;
                Err(EffectDispatchError::BackendFailure { effect_id, detail })
            }
        }
    }

    pub fn dispatch_wire(&mut self, request_bytes: &[u8]) -> Result<Vec<u8>, EffectDispatchError> {
        let request = EffectRequest::decode_canonical(request_bytes, self.budget.max_payload_bytes)?;
        let response = self.dispatch(request)?;
        response.encode_canonical()
    }

    pub fn receipts(&self) -> &[EffectAuditReceipt] {
        &self.receipts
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

    pub const fn budget(&self) -> EffectBudget {
        self.budget
    }

    fn push_receipt(&mut self, input: ReceiptRecordInput) -> Result<(), EffectDispatchError> {
        let sequence = self.next_sequence;
        if let Some(next) = self.next_sequence.checked_add(1) {
            self.next_sequence = next;
        }
        let body = molten_preserves_shell::record(AUDIT_LABEL, vec![
            molten_preserves_shell::string(EFFECT_AUDIT_RECEIPT_SCHEMA),
            molten_preserves_shell::string(EFFECT_PROFILE_ID),
            molten_preserves_shell::string(&self.actor_id),
            molten_preserves_shell::u64_value(self.turn),
            molten_preserves_shell::u64_value(u64::from(sequence)),
            molten_preserves_shell::string(&input.effect_id),
            molten_preserves_shell::string(input.capability.map_or("undeclared", EffectCapability::as_str)),
            molten_preserves_shell::string(&input.request_ref),
            molten_preserves_shell::string(input.response_ref.as_deref().unwrap_or("none")),
            molten_preserves_shell::u64_value(input.fuel_charged),
            molten_preserves_shell::u64_value(input.payload_bytes as u64),
            molten_preserves_shell::string(input.outcome.as_str()),
        ]);
        let receipt_ref =
            molten_preserves_shell::canonical_hash(&body).map_err(|e| EffectDispatchError::Codec(e.to_string()))?;
        self.receipts.push(EffectAuditReceipt {
            schema: EFFECT_AUDIT_RECEIPT_SCHEMA.to_string(),
            profile_id: EFFECT_PROFILE_ID.to_string(),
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
            receipt_ref,
        });
        Ok(())
    }
}

/// SpaceWasm [`authority::EffectPort`] bridge backed by a capability-gated
/// [`TypedEffectDispatcher`].
pub struct SpaceWasmEffectPort<B: EffectBackend> {
    dispatcher: RefCell<TypedEffectDispatcher<B>>,
}

impl<B: EffectBackend> SpaceWasmEffectPort<B> {
    pub fn new(dispatcher: TypedEffectDispatcher<B>) -> Self {
        Self {
            dispatcher: RefCell::new(dispatcher),
        }
    }

    pub fn receipts(&self) -> Result<Vec<EffectAuditReceipt>, continuation::Failure> {
        let guard = self
            .dispatcher
            .try_borrow()
            .map_err(|_| continuation::Failure::Denied("reentrant-effect-receipt-read".into()))?;
        Ok(guard.receipts().to_vec())
    }
}

impl<B: EffectBackend> authority::EffectPort for SpaceWasmEffectPort<B> {
    fn perform(&self, name: &str, bytes: &[u8]) -> Result<host::Reply, continuation::Failure> {
        if name != EFFECT_HOSTCALL_NAME {
            return Err(continuation::Failure::Denied(format!("undeclared-spacewasm-hostcall:{name}")));
        }
        let mut dispatcher = self
            .dispatcher
            .try_borrow_mut()
            .map_err(|_| continuation::Failure::Denied("reentrant-effect-dispatch".into()))?;
        let reply_bytes = dispatcher.dispatch_wire(bytes).map_err(EffectDispatchError::into_spacewasm_failure)?;
        Ok(host::Reply {
            bytes: reply_bytes,
            pause: false,
        })
    }
}

/// Bounded turn context exposing ergonomic typed effects to SpaceWasm guest actors.
pub struct GuestContext<'a, B: EffectBackend> {
    dispatcher: &'a mut TypedEffectDispatcher<B>,
    memory_used: usize,
}

impl<'a, B: EffectBackend> GuestContext<'a, B> {
    pub fn new(dispatcher: &'a mut TypedEffectDispatcher<B>) -> Self {
        Self {
            dispatcher,
            memory_used: 0,
        }
    }

    pub fn reserve_memory(&mut self, bytes: usize) -> Result<(), EffectDispatchError> {
        let max_mem = self.dispatcher.budget().max_memory_bytes;
        let Some(remaining) = max_mem.checked_sub(self.memory_used) else {
            return Err(EffectDispatchError::MemoryExceeded {
                requested: bytes,
                remaining: 0,
            });
        };
        let Some(next) = self.memory_used.checked_add(bytes) else {
            return Err(EffectDispatchError::MemoryExceeded {
                requested: bytes,
                remaining,
            });
        };
        if next > max_mem {
            return Err(EffectDispatchError::MemoryExceeded {
                requested: bytes,
                remaining,
            });
        }
        self.memory_used = next;
        Ok(())
    }

    pub fn kv_read(&mut self, key: impl Into<String>) -> Result<Option<Vec<u8>>, EffectDispatchError> {
        match self.dispatcher.dispatch(EffectRequest::KvRead { key: key.into() })? {
            EffectResponse::KvValue(v) => Ok(v),
            _ => Err(EffectDispatchError::UnexpectedResponse { expected: "KvValue" }),
        }
    }

    pub fn kv_write(&mut self, key: impl Into<String>, value: Vec<u8>) -> Result<(), EffectDispatchError> {
        match self.dispatcher.dispatch(EffectRequest::KvWrite { key: key.into(), value })? {
            EffectResponse::Ack => Ok(()),
            _ => Err(EffectDispatchError::UnexpectedResponse { expected: "Ack" }),
        }
    }

    pub fn emit_telemetry(&mut self, metric: impl Into<String>, value: u64) -> Result<(), EffectDispatchError> {
        match self.dispatcher.dispatch(EffectRequest::EmitTelemetry {
            metric: metric.into(),
            value,
        })? {
            EffectResponse::Ack => Ok(()),
            _ => Err(EffectDispatchError::UnexpectedResponse { expected: "Ack" }),
        }
    }
}

/// Ergonomic fabric actor trait for SpaceWasm guests (<50 LOC per actor).
pub trait FabricActor {
    type State;
    type Input;
    type Output;
    type Error;

    fn required_capabilities(&self) -> &'static [EffectCapability];

    fn handle_turn<B: EffectBackend>(
        &mut self,
        state: &mut Self::State,
        input: Self::Input,
        ctx: &mut GuestContext<'_, B>,
    ) -> Result<Self::Output, Self::Error>;
}

fn check_arity(args: &[preserves::Value<IOValue>], expected: usize, op: &str) -> Result<(), EffectDispatchError> {
    if args.len() != expected {
        return Err(EffectDispatchError::Codec(format!("effect '{op}' expected {expected} args, got {}", args.len())));
    }
    Ok(())
}

fn arg_string(
    args: &[preserves::Value<IOValue>],
    idx: usize,
    expected: usize,
    op: &str,
) -> Result<String, EffectDispatchError> {
    check_arity(args, expected, op)?;
    arg_string_at(args, idx, op)
}

fn arg_string_at(args: &[preserves::Value<IOValue>], idx: usize, field: &str) -> Result<String, EffectDispatchError> {
    args.get(idx)
        .and_then(|v| v.as_string())
        .map(|s| s.as_ref().to_string())
        .ok_or_else(|| EffectDispatchError::Codec(format!("expected string for {field}")))
}

fn arg_bytes_at(args: &[preserves::Value<IOValue>], idx: usize, field: &str) -> Result<Vec<u8>, EffectDispatchError> {
    args.get(idx)
        .and_then(|v| v.as_bytestring())
        .map(|b| b.to_vec())
        .ok_or_else(|| EffectDispatchError::Codec(format!("expected bytes for {field}")))
}

fn arg_u64_at(args: &[preserves::Value<IOValue>], idx: usize, field: &str) -> Result<u64, EffectDispatchError> {
    args.get(idx)
        .and_then(|v| v.as_u64().and_then(Result::ok))
        .ok_or_else(|| EffectDispatchError::Codec(format!("expected u64 for {field}")))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::authority::EffectPort;

    #[derive(Default)]
    struct MockBackend {
        kv: BTreeMap<String, Vec<u8>>,
        telemetry: Vec<(String, u64)>,
    }

    impl EffectBackend for MockBackend {
        fn execute_effect(&mut self, _actor_id: &str, request: &EffectRequest) -> Result<EffectResponse, String> {
            match request {
                EffectRequest::KvRead { key } => Ok(EffectResponse::KvValue(self.kv.get(key).cloned())),
                EffectRequest::KvWrite { key, value } => {
                    self.kv.insert(key.clone(), value.clone());
                    Ok(EffectResponse::Ack)
                }
                EffectRequest::EmitTelemetry { metric, value } => {
                    self.telemetry.push((metric.clone(), *value));
                    Ok(EffectResponse::Ack)
                }
                EffectRequest::DataspaceAssert { .. } => Ok(EffectResponse::DataspaceHandle("ds-1".into())),
                EffectRequest::DataspaceRetract { .. } | EffectRequest::TimerSchedule { .. } => Ok(EffectResponse::Ack),
                EffectRequest::BlobGet { .. } => Ok(EffectResponse::BlobBytes(Vec::new())),
                EffectRequest::BlobPut { payload } => Ok(EffectResponse::BlobStored {
                    content_ref: molten_preserves_shell::content_ref_from_bytes(payload),
                }),
                EffectRequest::Unknown { effect_id, .. } => Err(format!("unknown:{effect_id}")),
            }
        }
    }

    struct MiniKvActor;

    impl FabricActor for MiniKvActor {
        type State = u64;
        type Input = u64;
        type Output = u64;
        type Error = EffectDispatchError;

        fn required_capabilities(&self) -> &'static [EffectCapability] {
            &[
                EffectCapability::KvRead,
                EffectCapability::KvWrite,
                EffectCapability::EmitTelemetry,
            ]
        }

        fn handle_turn<B: EffectBackend>(
            &mut self,
            state: &mut Self::State,
            delta: Self::Input,
            ctx: &mut GuestContext<'_, B>,
        ) -> Result<Self::Output, Self::Error> {
            ctx.reserve_memory(128)?;
            let cur = ctx.kv_read("val")?.and_then(|b| b.try_into().ok()).map_or(*state, u64::from_le_bytes);
            let next = cur.saturating_add(delta);
            ctx.kv_write("val", next.to_le_bytes().to_vec())?;
            ctx.emit_telemetry("val.updated", next)?;
            *state = next;
            Ok(next)
        }
    }

    #[test]
    fn spacewasm_effect_port_gates_capabilities_and_emits_audit_receipts() {
        let dispatcher = TypedEffectDispatcher::new(
            "sw-actor-1",
            1,
            &[EffectCapability::KvWrite],
            EffectBudget::default(),
            MockBackend::default(),
        )
        .unwrap();
        let port = SpaceWasmEffectPort::new(dispatcher);

        let write_wire = EffectRequest::KvWrite {
            key: "k".into(),
            value: b"v".to_vec(),
        }
        .encode_canonical()
        .unwrap();
        let reply = port.perform(EFFECT_HOSTCALL_NAME, &write_wire).unwrap();
        let decoded = EffectResponse::decode_canonical(&reply.bytes, 65_536).unwrap();
        assert_eq!(decoded, EffectResponse::Ack);

        // Denied capability maps fail-closed to continuation::Failure::Denied.
        let read_wire = EffectRequest::KvRead { key: "k".into() }.encode_canonical().unwrap();
        assert!(matches!(
            port.perform(EFFECT_HOSTCALL_NAME, &read_wire),
            Err(continuation::Failure::Denied(msg)) if msg.contains("kv.read")
        ));

        // Undeclared hostcall name fails closed.
        assert!(matches!(port.perform("ambient-fs", &write_wire), Err(continuation::Failure::Denied(_))));

        let receipts = port.receipts().unwrap();
        assert_eq!(receipts.len(), 2);
        assert_eq!(receipts[0].outcome, EffectAuditOutcome::Allowed);
        assert_eq!(receipts[1].outcome, EffectAuditOutcome::DeniedCapability);
    }

    #[test]
    fn spacewasm_fuel_cost_overflow_fails_closed() {
        let budget = EffectBudget {
            max_fuel: u64::MAX,
            fuel_per_effect: u64::MAX,
            max_payload_bytes: 1024,
            max_effects_per_turn: 4,
            max_memory_bytes: 1024,
        };
        let dispatcher =
            TypedEffectDispatcher::new("sw-overflow", 2, &[EffectCapability::KvRead], budget, MockBackend::default())
                .unwrap();
        let port = SpaceWasmEffectPort::new(dispatcher);
        let read_wire = EffectRequest::KvRead { key: "k".into() }.encode_canonical().unwrap();
        assert!(matches!(port.perform(EFFECT_HOSTCALL_NAME, &read_wire), Err(continuation::Failure::TotalFuel)));
        let receipts = port.receipts().unwrap();
        assert_eq!(receipts.len(), 1);
        assert_eq!(receipts[0].outcome, EffectAuditOutcome::DeniedFuelExhausted);
    }

    #[test]
    fn spacewasm_mini_actor_runs_cleanly_through_guest_context() {
        let mut actor = MiniKvActor;
        let mut dispatcher = TypedEffectDispatcher::new(
            "sw-mini-1",
            7,
            actor.required_capabilities(),
            EffectBudget::default(),
            MockBackend::default(),
        )
        .unwrap();
        let mut state = 10u64;
        let mut ctx = GuestContext::new(&mut dispatcher);
        let out = actor.handle_turn(&mut state, 5, &mut ctx).unwrap();
        assert_eq!(out, 15);
        assert_eq!(state, 15);
        assert_eq!(dispatcher.receipts().len(), 3);
    }
}

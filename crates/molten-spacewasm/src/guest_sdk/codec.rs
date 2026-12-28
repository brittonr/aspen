//! Preserves argument decoders for typed WIT effect requests and responses.

use preserves::IOValue;

use super::envelope::EffectRequest;
use super::envelope::EffectResponse;
use super::types::AUDIT_LABEL;
use super::types::EFFECT_AUDIT_RECEIPT_SCHEMA;
use super::types::EFFECT_PROFILE_ID;
use super::types::EffectAuditOutcome;
use super::types::EffectAuditReceipt;
use super::types::EffectCapability;
use super::types::EffectDispatchError;

pub(super) struct ReceiptBuildInput<'a> {
    pub(super) actor_id: &'a str,
    pub(super) turn: u64,
    pub(super) sequence: u32,
    pub(super) effect_id: String,
    pub(super) capability: Option<EffectCapability>,
    pub(super) request_ref: String,
    pub(super) response_ref: Option<String>,
    pub(super) fuel_charged: u64,
    pub(super) payload_bytes: usize,
    pub(super) outcome: EffectAuditOutcome,
}

pub(super) fn build_audit_receipt(input: ReceiptBuildInput<'_>) -> Result<EffectAuditReceipt, EffectDispatchError> {
    let body = molten_preserves_shell::record(AUDIT_LABEL, vec![
        molten_preserves_shell::string(EFFECT_AUDIT_RECEIPT_SCHEMA),
        molten_preserves_shell::string(EFFECT_PROFILE_ID),
        molten_preserves_shell::string(input.actor_id),
        molten_preserves_shell::u64_value(input.turn),
        molten_preserves_shell::u64_value(u64::from(input.sequence)),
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
    Ok(EffectAuditReceipt {
        schema: EFFECT_AUDIT_RECEIPT_SCHEMA.to_string(),
        profile_id: EFFECT_PROFILE_ID.to_string(),
        actor_id: input.actor_id.to_string(),
        turn: input.turn,
        sequence: input.sequence,
        effect_id: input.effect_id,
        capability: input.capability,
        request_ref: input.request_ref,
        response_ref: input.response_ref,
        fuel_charged: input.fuel_charged,
        payload_bytes: input.payload_bytes,
        outcome: input.outcome,
        receipt_ref,
    })
}

pub(super) fn decode_request_args(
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

pub(super) fn decode_response_args(
    tag: &str,
    args: &[preserves::Value<IOValue>],
) -> Result<EffectResponse, EffectDispatchError> {
    match tag {
        "kv-miss" => {
            check_arity(args, 0, "kv-miss")?;
            Ok(EffectResponse::KvValue(None))
        }
        "kv-hit" => {
            check_arity(args, 1, "kv-hit")?;
            Ok(EffectResponse::KvValue(Some(arg_bytes_at(args, 0, "kv-hit.bytes")?)))
        }
        "ack" => {
            check_arity(args, 0, "ack")?;
            Ok(EffectResponse::Ack)
        }
        "dataspace-handle" => Ok(EffectResponse::DataspaceHandle(arg_string(args, 0, 1, "dataspace-handle")?)),
        "blob-bytes" => {
            check_arity(args, 1, "blob-bytes")?;
            Ok(EffectResponse::BlobBytes(arg_bytes_at(args, 0, "blob-bytes.bytes")?))
        }
        "blob-stored" => Ok(EffectResponse::BlobStored {
            content_ref: arg_string(args, 0, 1, "blob-stored")?,
        }),
        other => Err(EffectDispatchError::Codec(format!("unknown response tag '{other}'"))),
    }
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

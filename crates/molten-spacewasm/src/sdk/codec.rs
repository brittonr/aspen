//! Preserves argument decoders for typed WIT effect requests and responses.

pub(super) struct ReceiptBuildInput<'a> {
    pub(super) actor_id: &'a str,
    pub(super) turn: u64,
    pub(super) sequence: u32,
    pub(super) effect_id: String,
    pub(super) capability: Option<super::types::EffectCapability>,
    pub(super) request_ref: String,
    pub(super) response_ref: Option<String>,
    pub(super) fuel_charged: u64,
    pub(super) payload_bytes: u64,
    pub(super) outcome: super::types::EffectAuditOutcome,
}

pub(super) fn build_audit_receipt(
    input: ReceiptBuildInput<'_>,
) -> Result<super::types::EffectAuditReceipt, super::types::EffectDispatchError> {
    let body = molten_preserves_shell::record(super::types::AUDIT_LABEL, vec![
        molten_preserves_shell::string(super::types::EFFECT_AUDIT_RECEIPT_SCHEMA),
        molten_preserves_shell::string(super::types::EFFECT_PROFILE_ID),
        molten_preserves_shell::string(input.actor_id),
        molten_preserves_shell::u64_value(input.turn),
        molten_preserves_shell::u64_value(u64::from(input.sequence)),
        molten_preserves_shell::string(&input.effect_id),
        molten_preserves_shell::string(input.capability.map_or("undeclared", super::types::EffectCapability::as_str)),
        molten_preserves_shell::string(&input.request_ref),
        molten_preserves_shell::string(input.response_ref.as_deref().unwrap_or("none")),
        molten_preserves_shell::u64_value(input.fuel_charged),
        molten_preserves_shell::u64_value(input.payload_bytes),
        molten_preserves_shell::string(input.outcome.as_str()),
    ]);
    let receipt_ref = molten_preserves_shell::canonical_hash(&body)
        .map_err(|e| super::types::EffectDispatchError::Codec(e.to_string()))?;
    debug_assert!(!receipt_ref.is_empty());
    debug_assert!(body.is_record());
    Ok(super::types::EffectAuditReceipt {
        schema: super::types::EFFECT_AUDIT_RECEIPT_SCHEMA.to_string(),
        profile_id: super::types::EFFECT_PROFILE_ID.to_string(),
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
    args: &[preserves::Value<preserves::IOValue>],
) -> Result<super::envelope::EffectRequest, super::types::EffectDispatchError> {
    match effect_id {
        "kv.read" => Ok(super::envelope::EffectRequest::KvRead {
            key: arg_string(args, StringArgSpec {
                idx: 0,
                expected: 1,
                op: "kv.read",
            })?,
        }),
        "kv.write" => {
            check_arity(args, 2, "kv.write")?;
            Ok(super::envelope::EffectRequest::KvWrite {
                key: arg_string_at(args, 0, "kv.write.key")?,
                value: arg_bytes_at(args, 1, "kv.write.value")?,
            })
        }
        "dataspace.assert" => {
            check_arity(args, 1, "dataspace.assert")?;
            Ok(super::envelope::EffectRequest::DataspaceAssert {
                assertion: arg_bytes_at(args, 0, "dataspace.assert.assertion")?,
            })
        }
        "dataspace.retract" => Ok(super::envelope::EffectRequest::DataspaceRetract {
            handle: arg_string(args, StringArgSpec {
                idx: 0,
                expected: 1,
                op: "dataspace.retract",
            })?,
        }),
        "timer.schedule" => {
            check_arity(args, 2, "timer.schedule")?;
            Ok(super::envelope::EffectRequest::TimerSchedule {
                timer_id: arg_string_at(args, 0, "timer.schedule.timer_id")?,
                wait_ticks: arg_u64_at(args, 1, "timer.schedule.delay_ticks")?,
            })
        }
        "blob.get" => Ok(super::envelope::EffectRequest::BlobGet {
            content_ref: arg_string(args, StringArgSpec {
                idx: 0,
                expected: 1,
                op: "blob.get",
            })?,
        }),
        "blob.put" => {
            check_arity(args, 1, "blob.put")?;
            Ok(super::envelope::EffectRequest::BlobPut {
                payload: arg_bytes_at(args, 0, "blob.put.payload")?,
            })
        }
        "telemetry.emit" => {
            check_arity(args, 2, "telemetry.emit")?;
            Ok(super::envelope::EffectRequest::EmitTelemetry {
                metric: arg_string_at(args, 0, "telemetry.emit.metric")?,
                value: arg_u64_at(args, 1, "telemetry.emit.value")?,
            })
        }
        other => {
            let payload = args.first().and_then(|v| v.as_bytestring().map(|b| b.to_vec())).unwrap_or_default();
            Ok(super::envelope::EffectRequest::Unknown {
                effect_id: other.to_string(),
                payload,
            })
        }
    }
}

pub(super) fn decode_response_args(
    tag: &str,
    args: &[preserves::Value<preserves::IOValue>],
) -> Result<super::envelope::EffectResponse, super::types::EffectDispatchError> {
    match tag {
        "kv-miss" => {
            check_arity(args, 0, "kv-miss")?;
            Ok(super::envelope::EffectResponse::KvValue(None))
        }
        "kv-hit" => {
            check_arity(args, 1, "kv-hit")?;
            Ok(super::envelope::EffectResponse::KvValue(Some(arg_bytes_at(args, 0, "kv-hit.bytes")?)))
        }
        "ack" => {
            check_arity(args, 0, "ack")?;
            Ok(super::envelope::EffectResponse::Ack)
        }
        "dataspace-handle" => Ok(super::envelope::EffectResponse::DataspaceHandle(arg_string(args, StringArgSpec {
            idx: 0,
            expected: 1,
            op: "dataspace-handle",
        })?)),
        "blob-bytes" => {
            check_arity(args, 1, "blob-bytes")?;
            Ok(super::envelope::EffectResponse::BlobBytes(arg_bytes_at(args, 0, "blob-bytes.bytes")?))
        }
        "blob-stored" => Ok(super::envelope::EffectResponse::BlobStored {
            content_ref: arg_string(args, StringArgSpec {
                idx: 0,
                expected: 1,
                op: "blob-stored",
            })?,
        }),
        other => Err(super::types::EffectDispatchError::Codec(format!("unknown response tag '{other}'"))),
    }
}

fn check_arity(
    args: &[preserves::Value<preserves::IOValue>],
    expected: usize,
    op: &str,
) -> Result<(), super::types::EffectDispatchError> {
    if args.len() != expected {
        return Err(super::types::EffectDispatchError::Codec(format!(
            "effect '{op}' expected {expected} args, got {}",
            args.len()
        )));
    }
    Ok(())
}

struct StringArgSpec<'a> {
    idx: usize,
    expected: usize,
    op: &'a str,
}

fn arg_string(
    args: &[preserves::Value<preserves::IOValue>],
    spec: StringArgSpec<'_>,
) -> Result<String, super::types::EffectDispatchError> {
    check_arity(args, spec.expected, spec.op)?;
    arg_string_at(args, spec.idx, spec.op)
}

fn arg_string_at(
    args: &[preserves::Value<preserves::IOValue>],
    idx: usize,
    field: &str,
) -> Result<String, super::types::EffectDispatchError> {
    args.get(idx)
        .and_then(|v| v.as_string())
        .map(|s| s.as_ref().to_string())
        .ok_or_else(|| super::types::EffectDispatchError::Codec(format!("expected string for {field}")))
}

fn arg_bytes_at(
    args: &[preserves::Value<preserves::IOValue>],
    idx: usize,
    field: &str,
) -> Result<Vec<u8>, super::types::EffectDispatchError> {
    args.get(idx)
        .and_then(|v| v.as_bytestring())
        .map(|b| b.to_vec())
        .ok_or_else(|| super::types::EffectDispatchError::Codec(format!("expected bytes for {field}")))
}

fn arg_u64_at(
    args: &[preserves::Value<preserves::IOValue>],
    idx: usize,
    field: &str,
) -> Result<u64, super::types::EffectDispatchError> {
    args.get(idx)
        .and_then(|v| v.as_u64().and_then(Result::ok))
        .ok_or_else(|| super::types::EffectDispatchError::Codec(format!("expected u64 for {field}")))
}

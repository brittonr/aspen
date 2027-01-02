use crate::adapters::*;

pub(in crate::adapters) fn encode_versioned_value(value: &VersionedValue) -> molten_node_host::error::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    push_u64(&mut bytes, value.version);
    push_blob(&mut bytes, value.value_ref.as_bytes())?;
    push_blob(&mut bytes, &value.value)?;
    Ok(bytes)
}

pub(in crate::adapters) fn decode_versioned_value(bytes: &[u8]) -> molten_node_host::error::Result<VersionedValue> {
    let mut cursor = ByteCursor::new(bytes);
    let version = cursor.take_u64()?;
    let value_ref = cursor.take_string()?;
    let value = cursor.take_blob()?.to_vec();
    cursor.finish()?;
    Ok(VersionedValue {
        value,
        value_ref,
        version,
    })
}

pub(in crate::adapters) fn encode_snapshot(snapshot: &SnapshotRecord) -> molten_node_host::error::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    push_byte(&mut bytes, encode_snapshot_kind(snapshot.kind));
    push_blob(&mut bytes, snapshot.content_ref.as_bytes())?;
    push_blob(&mut bytes, snapshot.source_namespace.as_bytes())?;
    push_u64(&mut bytes, snapshot.source_generation);
    push_blob(&mut bytes, snapshot.value_schema_ref.as_bytes())?;
    push_optional_u64(&mut bytes, snapshot.covered_log_sequence);
    push_blob(&mut bytes, snapshot.ordered_state_ref.as_bytes())?;
    push_byte(&mut bytes, encode_level(snapshot.durability));
    push_byte(&mut bytes, u8::from(snapshot.corrupted));
    Ok(bytes)
}

pub(in crate::adapters) fn decode_snapshot(
    snapshot_ref: &str,
    bytes: &[u8],
) -> molten_node_host::error::Result<SnapshotRecord> {
    let mut cursor = ByteCursor::new(bytes);
    let kind = decode_snapshot_kind(cursor.take_byte()?)?;
    let content_ref = cursor.take_string()?;
    let source_namespace = cursor.take_string()?;
    let source_generation = cursor.take_u64()?;
    let value_schema_ref = cursor.take_string()?;
    let covered_log_sequence = cursor.take_optional_u64()?;
    let ordered_state_ref = cursor.take_string()?;
    let durability = decode_level(cursor.take_byte()?)?;
    let is_corrupted = decode_bool(cursor.take_byte()?)?;
    cursor.finish()?;
    debug_assert!(!snapshot_ref.is_empty());
    debug_assert!(!content_ref.is_empty());
    Ok(SnapshotRecord {
        kind,
        snapshot_ref: snapshot_ref.to_string(),
        content_ref,
        source_namespace,
        source_generation,
        value_schema_ref,
        covered_log_sequence,
        ordered_state_ref,
        durability,
        corrupted: is_corrupted,
    })
}

pub(in crate::adapters) fn encode_effect(effect: &EffectTransactionState) -> molten_node_host::error::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    push_u64(&mut bytes, effect.generation);
    push_blob(&mut bytes, effect.operation_ref.as_bytes())?;
    push_byte(&mut bytes, encode_phase(effect.phase));
    push_optional_u64(&mut bytes, effect.expires_at_tick);
    for flag in [
        effect.profile.durable_reservation,
        effect.profile.exclusive,
        effect.profile.expiring,
        effect.profile.idempotent_commit,
        effect.profile.compensating_abort,
    ] {
        push_byte(&mut bytes, u8::from(flag));
    }
    Ok(bytes)
}

pub(in crate::adapters) fn decode_effect(
    transaction_id: &str,
    bytes: &[u8],
) -> molten_node_host::error::Result<EffectTransactionState> {
    let mut cursor = ByteCursor::new(bytes);
    let generation = cursor.take_u64()?;
    let operation_ref = cursor.take_string()?;
    let phase = decode_phase(cursor.take_byte()?)?;
    let expires_at_tick = cursor.take_optional_u64()?;
    let is_durable_reservation = decode_bool(cursor.take_byte()?)?;
    let is_exclusive = decode_bool(cursor.take_byte()?)?;
    let is_expiring = decode_bool(cursor.take_byte()?)?;
    let is_idempotent_commit = decode_bool(cursor.take_byte()?)?;
    let is_compensating_abort = decode_bool(cursor.take_byte()?)?;
    cursor.finish()?;
    debug_assert!(!transaction_id.is_empty());
    debug_assert!(!operation_ref.is_empty());
    Ok(EffectTransactionState {
        transaction_id: transaction_id.to_string(),
        generation,
        operation_ref,
        phase,
        expires_at_tick,
        profile: EffectTransactionProfile {
            durable_reservation: is_durable_reservation,
            exclusive: is_exclusive,
            expiring: is_expiring,
            idempotent_commit: is_idempotent_commit,
            compensating_abort: is_compensating_abort,
        },
    })
}

pub(in crate::adapters) fn encode_level(level: DurabilityLevel) -> u8 {
    match level {
        DurabilityLevel::Buffered => LEVEL_BUFFERED,
        DurabilityLevel::ProcessLoss => LEVEL_PROCESS_LOSS,
        DurabilityLevel::MachineLoss => LEVEL_MACHINE_LOSS,
    }
}

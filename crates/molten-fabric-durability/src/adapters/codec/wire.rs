use crate::adapters::*;

pub(in crate::adapters) fn decode_level(value: u8) -> molten_node_host::error::Result<DurabilityLevel> {
    match value {
        LEVEL_BUFFERED => Ok(DurabilityLevel::Buffered),
        LEVEL_PROCESS_LOSS => Ok(DurabilityLevel::ProcessLoss),
        LEVEL_MACHINE_LOSS => Ok(DurabilityLevel::MachineLoss),
        _ => Err(molten_node_host::error::Failure::invalid_harness(format!("unknown durability level code {value}"))),
    }
}

pub(in crate::adapters) fn encode_snapshot_kind(kind: SnapshotKind) -> u8 {
    match kind {
        SnapshotKind::Snapshot => SNAPSHOT_KIND_SNAPSHOT,
        SnapshotKind::Checkpoint => SNAPSHOT_KIND_CHECKPOINT,
    }
}

pub(in crate::adapters) fn decode_snapshot_kind(value: u8) -> molten_node_host::error::Result<SnapshotKind> {
    match value {
        SNAPSHOT_KIND_SNAPSHOT => Ok(SnapshotKind::Snapshot),
        SNAPSHOT_KIND_CHECKPOINT => Ok(SnapshotKind::Checkpoint),
        _ => Err(molten_node_host::error::Failure::invalid_harness(format!("unknown snapshot kind code {value}"))),
    }
}

pub(in crate::adapters) fn encode_phase(phase: EffectTransactionPhase) -> u8 {
    match phase {
        EffectTransactionPhase::Reserved => PHASE_RESERVED,
        EffectTransactionPhase::Committed => PHASE_COMMITTED,
        EffectTransactionPhase::Aborted => PHASE_ABORTED,
        EffectTransactionPhase::Expired => PHASE_EXPIRED,
        EffectTransactionPhase::Uncertain => PHASE_UNCERTAIN,
        EffectTransactionPhase::ReconciledCommitted => PHASE_RECONCILED_COMMITTED,
        EffectTransactionPhase::ReconciledAborted => PHASE_RECONCILED_ABORTED,
    }
}

pub(in crate::adapters) fn decode_phase(value: u8) -> molten_node_host::error::Result<EffectTransactionPhase> {
    match value {
        PHASE_RESERVED => Ok(EffectTransactionPhase::Reserved),
        PHASE_COMMITTED => Ok(EffectTransactionPhase::Committed),
        PHASE_ABORTED => Ok(EffectTransactionPhase::Aborted),
        PHASE_EXPIRED => Ok(EffectTransactionPhase::Expired),
        PHASE_UNCERTAIN => Ok(EffectTransactionPhase::Uncertain),
        PHASE_RECONCILED_COMMITTED => Ok(EffectTransactionPhase::ReconciledCommitted),
        PHASE_RECONCILED_ABORTED => Ok(EffectTransactionPhase::ReconciledAborted),
        _ => Err(molten_node_host::error::Failure::invalid_harness(format!("unknown effect phase code {value}"))),
    }
}

pub(in crate::adapters) fn push_byte(bytes: &mut impl molten_preserves_core::bounded::VecSink<u8>, value: u8) {
    bytes.push_item(value);
}

pub(in crate::adapters) fn push_u64(bytes: &mut impl molten_preserves_core::bounded::VecSink<u8>, value: u64) {
    bytes.extend_cloned_items(&value.to_be_bytes());
}

pub(in crate::adapters) fn push_optional_u64(
    bytes: &mut impl molten_preserves_core::bounded::VecSink<u8>,
    value: Option<u64>,
) {
    push_byte(bytes, u8::from(value.is_some()));
    if let Some(value) = value {
        push_u64(bytes, value);
    }
}

pub(in crate::adapters) fn push_blob(
    bytes: &mut impl molten_preserves_core::bounded::VecSink<u8>,
    value: &[u8],
) -> molten_node_host::error::Result<()> {
    push_u64(bytes, byte_count(value.len())?);
    bytes.extend_cloned_items(value);
    Ok(())
}

pub(in crate::adapters) struct ByteCursor<'a> {
    bytes: &'a [u8],
    offset_bytes: usize,
}

impl<'a> ByteCursor<'a> {
    pub(in crate::adapters) const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset_bytes: 0 }
    }

    pub(in crate::adapters) fn take_byte(&mut self) -> molten_node_host::error::Result<u8> {
        let value = self
            .bytes
            .get(self.offset_bytes)
            .copied()
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("truncated durable adapter record"))?;
        self.offset_bytes = self
            .offset_bytes
            .checked_add(1)
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("durable adapter cursor overflow"))?;
        Ok(value)
    }

    pub(in crate::adapters) fn take_u64(&mut self) -> molten_node_host::error::Result<u64> {
        let end = self
            .offset_bytes
            .checked_add(LENGTH_PREFIX_BYTES)
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("durable adapter cursor overflow"))?;
        let bytes = self
            .bytes
            .get(self.offset_bytes..end)
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("truncated durable adapter integer"))?;
        let array: [u8; LENGTH_PREFIX_BYTES] = bytes
            .try_into()
            .map_err(|_| molten_node_host::error::Failure::invalid_harness("invalid durable adapter integer width"))?;
        self.offset_bytes = end;
        Ok(u64::from_be_bytes(array))
    }

    pub(in crate::adapters) fn take_blob(&mut self) -> molten_node_host::error::Result<&'a [u8]> {
        let length_bytes = usize::try_from(self.take_u64()?)
            .map_err(|_| molten_node_host::error::Failure::invalid_harness("durable adapter blob length overflow"))?;
        let end = self
            .offset_bytes
            .checked_add(length_bytes)
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("durable adapter cursor overflow"))?;
        let value = self
            .bytes
            .get(self.offset_bytes..end)
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("truncated durable adapter blob"))?;
        self.offset_bytes = end;
        Ok(value)
    }

    pub(in crate::adapters) fn take_string(&mut self) -> molten_node_host::error::Result<String> {
        String::from_utf8(self.take_blob()?.to_vec()).map_err(|error| {
            molten_node_host::error::Failure::invalid_harness(format!("durable adapter string is not UTF-8: {error}"))
        })
    }

    pub(in crate::adapters) fn take_optional_u64(&mut self) -> molten_node_host::error::Result<Option<u64>> {
        if decode_bool(self.take_byte()?)? {
            self.take_u64().map(Some)
        } else {
            Ok(None)
        }
    }

    pub(in crate::adapters) fn finish(&self) -> molten_node_host::error::Result<()> {
        if self.offset_bytes == self.bytes.len() {
            Ok(())
        } else {
            Err(molten_node_host::error::Failure::invalid_harness("durable adapter record contains trailing bytes"))
        }
    }
}

pub(in crate::adapters) fn decode_bool(value: u8) -> molten_node_host::error::Result<bool> {
    match value {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(molten_node_host::error::Failure::invalid_harness(format!(
            "invalid durable adapter boolean {value}"
        ))),
    }
}

pub(in crate::adapters) fn snapshot_file_stem(snapshot_ref: &str) -> molten_node_host::error::Result<&str> {
    snapshot_ref
        .strip_prefix("blake3:")
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("snapshot ref must be a BLAKE3 content ref"))
}

pub(in crate::adapters) fn blake3_ref(bytes: &[u8]) -> String {
    format!("blake3:{}", blake3::hash(bytes).to_hex())
}

pub(in crate::adapters) fn byte_count(value: usize) -> molten_node_host::error::Result<u64> {
    u64::try_from(value)
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("durable adapter byte count overflow"))
}

pub(in crate::adapters) struct ByteAddition {
    pub base_bytes: u64,
    pub added_bytes: u64,
}

pub(in crate::adapters) fn checked_adapter_add(input: ByteAddition) -> molten_node_host::error::Result<u64> {
    input
        .base_bytes
        .checked_add(input.added_bytes)
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("durable adapter byte accounting overflow"))
}

pub(in crate::adapters) fn adapter_error(error: impl std::fmt::Display) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("durable adapter error: {error}"))
}

pub(in crate::adapters) fn adapter_validation_error(
    label: &str,
    issues: &impl std::fmt::Debug,
) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("durable adapter {label} denied: {issues:?}"))
}

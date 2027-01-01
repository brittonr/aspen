//! Strict Preserves record decoders for replicated coordination snapshots.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) fn read_str(
    value: &molten_preserves_core::model::PackedValue,
    field: &str,
) -> Result<String, super::super::fault::ReplicatedCoordinationError> {
    value.as_str().map(str::to_owned).ok_or_else(|| {
        super::super::fault::ReplicatedCoordinationError::SnapshotDecode(format!("expected string for {field}"))
    })
}

pub(super) fn read_u64(
    value: &molten_preserves_core::model::PackedValue,
    field: &str,
) -> Result<u64, super::super::fault::ReplicatedCoordinationError> {
    let molten_preserves_core::model::PackedValue::SignedInteger(integer) = value else {
        return Err(super::super::fault::ReplicatedCoordinationError::SnapshotDecode(format!(
            "expected u64 for {field}"
        )));
    };
    integer.to_u64().ok_or_else(|| {
        super::super::fault::ReplicatedCoordinationError::SnapshotDecode(format!("u64 out of range for {field}"))
    })
}

fn read_i64(
    value: &molten_preserves_core::model::PackedValue,
    field: &str,
) -> Result<i64, super::super::fault::ReplicatedCoordinationError> {
    let molten_preserves_core::model::PackedValue::SignedInteger(integer) = value else {
        return Err(super::super::fault::ReplicatedCoordinationError::SnapshotDecode(format!(
            "expected i64 for {field}"
        )));
    };
    integer.to_i128().and_then(|val| i64::try_from(val).ok()).ok_or_else(|| {
        super::super::fault::ReplicatedCoordinationError::SnapshotDecode(format!("i64 out of range for {field}"))
    })
}

fn read_seq<'a>(
    value: &'a molten_preserves_core::model::PackedValue,
    field: &str,
) -> Result<&'a [molten_preserves_core::model::PackedValue], super::super::fault::ReplicatedCoordinationError> {
    type PackedValue = molten_preserves_core::model::PackedValue;
    match value {
        PackedValue::Sequence(items) => Ok(items.as_slice()),
        PackedValue::Boolean(_)
        | PackedValue::Double(_)
        | PackedValue::SignedInteger(_)
        | PackedValue::String(_)
        | PackedValue::ByteString(_)
        | PackedValue::Symbol(_)
        | PackedValue::Record(_)
        | PackedValue::Set(_)
        | PackedValue::Dictionary(_)
        | PackedValue::Embedded(_) => Err(super::super::fault::ReplicatedCoordinationError::SnapshotDecode(format!(
            "expected sequence for {field}"
        ))),
    }
}

pub(super) fn decode_locks(
    value: &molten_preserves_core::model::PackedValue,
) -> Result<
    alloc::collections::BTreeMap<String, super::super::types::ReplicatedLockEntry>,
    super::super::fault::ReplicatedCoordinationError,
> {
    read_seq(value, "locks")?
        .iter()
        .map(|item| {
            let fields = item.symbol_record_fields("lock-entry", 4).ok_or_else(|| {
                super::super::fault::ReplicatedCoordinationError::SnapshotDecode("expected <lock-entry ...>".into())
            })?;
            let key = read_str(&fields[0], "lock.key")?;
            let owner = read_str(&fields[1], "lock.owner")?;
            let fence = super::super::types::RaftFenceToken::from_packed_value(&fields[2])?;
            let lease_expires_tick = read_u64(&fields[3], "lock.lease_expires_tick")?;
            Ok((key, super::super::types::ReplicatedLockEntry {
                owner,
                fence,
                lease_expires_tick,
            }))
        })
        .collect()
}

pub(super) fn decode_semaphores(
    value: &molten_preserves_core::model::PackedValue,
) -> Result<
    alloc::collections::BTreeMap<String, super::super::types::ReplicatedSemaphoreState>,
    super::super::fault::ReplicatedCoordinationError,
> {
    read_seq(value, "semaphores")?
        .iter()
        .map(|item| {
            let fields = item
                .symbol_record_fields("semaphore-entry", 3)
                .ok_or_else(|| super::super::fault::ReplicatedCoordinationError::SnapshotDecode("expected <semaphore-entry ...>".into()))?;
            let key = read_str(&fields[0], "semaphore.key")?;
            let capacity = read_u64(&fields[1], "semaphore.capacity")?;
            let holders = read_seq(&fields[2], "semaphore.holders")?
                .iter()
                .map(|holder_val| {
                    let hfields = holder_val.symbol_record_fields("sem-holder", 4).ok_or_else(|| {
                        super::super::fault::ReplicatedCoordinationError::SnapshotDecode("expected <sem-holder ...>".into())
                    })?;
                    let holder = read_str(&hfields[0], "sem_holder.id")?;
                    let permits = read_u64(&hfields[1], "sem_holder.permits")?;
                    let fence = super::super::types::RaftFenceToken::from_packed_value(&hfields[2])?;
                    let lease_expires_tick = read_u64(&hfields[3], "sem_holder.lease_expires_tick")?;
                    Ok((holder, super::super::types::ReplicatedSemaphoreGrant {
                        permits,
                        fence,
                        lease_expires_tick,
                    }))
                })
                .collect::<Result<alloc::collections::BTreeMap<_, _>, super::super::fault::ReplicatedCoordinationError>>()?;
            Ok((key, super::super::types::ReplicatedSemaphoreState { capacity, holders }))
        })
        .collect()
}

pub(super) fn decode_counters(
    value: &molten_preserves_core::model::PackedValue,
) -> Result<alloc::collections::BTreeMap<String, i64>, super::super::fault::ReplicatedCoordinationError> {
    read_seq(value, "counters")?
        .iter()
        .map(|item| {
            let fields = item.symbol_record_fields("counter-entry", 2).ok_or_else(|| {
                super::super::fault::ReplicatedCoordinationError::SnapshotDecode("expected <counter-entry ...>".into())
            })?;
            let key = read_str(&fields[0], "counter.key")?;
            let val = read_i64(&fields[1], "counter.value")?;
            Ok((key, val))
        })
        .collect()
}

pub(super) fn decode_elections(
    value: &molten_preserves_core::model::PackedValue,
) -> Result<
    alloc::collections::BTreeMap<String, super::super::types::ReplicatedLeaderEntry>,
    super::super::fault::ReplicatedCoordinationError,
> {
    read_seq(value, "elections")?
        .iter()
        .map(|item| {
            let fields = item.symbol_record_fields("election-entry", 4).ok_or_else(|| {
                super::super::fault::ReplicatedCoordinationError::SnapshotDecode("expected <election-entry ...>".into())
            })?;
            let group = read_str(&fields[0], "election.group")?;
            let leader = read_str(&fields[1], "election.leader")?;
            let fence = super::super::types::RaftFenceToken::from_packed_value(&fields[2])?;
            let lease_expires_tick = read_u64(&fields[3], "election.lease_expires_tick")?;
            Ok((group, super::super::types::ReplicatedLeaderEntry {
                leader,
                fence,
                lease_expires_tick,
            }))
        })
        .collect()
}

pub(super) fn decode_fence_hwm(
    value: &molten_preserves_core::model::PackedValue,
) -> Result<
    alloc::collections::BTreeMap<String, super::super::types::RaftFenceToken>,
    super::super::fault::ReplicatedCoordinationError,
> {
    read_seq(value, "highest_fence_by_resource")?
        .iter()
        .map(|item| {
            let fields = item.symbol_record_fields("fence-hwm", 2).ok_or_else(|| {
                super::super::fault::ReplicatedCoordinationError::SnapshotDecode("expected <fence-hwm ...>".into())
            })?;
            let resource = read_str(&fields[0], "fence_hwm.resource")?;
            let fence = super::super::types::RaftFenceToken::from_packed_value(&fields[1])?;
            Ok((resource, fence))
        })
        .collect()
}

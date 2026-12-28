//! Strict Preserves record decoders for replicated coordination snapshots.

use alloc::collections::BTreeMap;

use molten_preserves_core::model::PackedValue;

use super::super::error::ReplicatedCoordinationError;
use super::super::types::RaftFenceToken;
use super::super::types::ReplicatedLeaderEntry;
use super::super::types::ReplicatedLockEntry;
use super::super::types::ReplicatedSemaphoreGrant;
use super::super::types::ReplicatedSemaphoreState;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) fn read_str(value: &PackedValue, field: &str) -> Result<String, ReplicatedCoordinationError> {
    value
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| ReplicatedCoordinationError::SnapshotDecode(format!("expected string for {field}")))
}

pub(super) fn read_u64(value: &PackedValue, field: &str) -> Result<u64, ReplicatedCoordinationError> {
    let PackedValue::SignedInteger(integer) = value else {
        return Err(ReplicatedCoordinationError::SnapshotDecode(format!("expected u64 for {field}")));
    };
    integer
        .to_u64()
        .ok_or_else(|| ReplicatedCoordinationError::SnapshotDecode(format!("u64 out of range for {field}")))
}

fn read_i64(value: &PackedValue, field: &str) -> Result<i64, ReplicatedCoordinationError> {
    let PackedValue::SignedInteger(integer) = value else {
        return Err(ReplicatedCoordinationError::SnapshotDecode(format!("expected i64 for {field}")));
    };
    integer
        .to_i128()
        .and_then(|val| i64::try_from(val).ok())
        .ok_or_else(|| ReplicatedCoordinationError::SnapshotDecode(format!("i64 out of range for {field}")))
}

fn read_seq<'a>(value: &'a PackedValue, field: &str) -> Result<&'a [PackedValue], ReplicatedCoordinationError> {
    match value {
        PackedValue::Sequence(items) => Ok(items.as_slice()),
        _ => Err(ReplicatedCoordinationError::SnapshotDecode(format!("expected sequence for {field}"))),
    }
}

pub(super) fn decode_locks(
    value: &PackedValue,
) -> Result<BTreeMap<String, ReplicatedLockEntry>, ReplicatedCoordinationError> {
    read_seq(value, "locks")?
        .iter()
        .map(|item| {
            let fields = item
                .symbol_record_fields("lock-entry", 4)
                .ok_or_else(|| ReplicatedCoordinationError::SnapshotDecode("expected <lock-entry ...>".into()))?;
            let key = read_str(&fields[0], "lock.key")?;
            let owner = read_str(&fields[1], "lock.owner")?;
            let fence = RaftFenceToken::from_packed_value(&fields[2])?;
            let lease_expires_tick = read_u64(&fields[3], "lock.lease_expires_tick")?;
            Ok((key, ReplicatedLockEntry {
                owner,
                fence,
                lease_expires_tick,
            }))
        })
        .collect()
}

pub(super) fn decode_semaphores(
    value: &PackedValue,
) -> Result<BTreeMap<String, ReplicatedSemaphoreState>, ReplicatedCoordinationError> {
    read_seq(value, "semaphores")?
        .iter()
        .map(|item| {
            let fields = item
                .symbol_record_fields("semaphore-entry", 3)
                .ok_or_else(|| ReplicatedCoordinationError::SnapshotDecode("expected <semaphore-entry ...>".into()))?;
            let key = read_str(&fields[0], "semaphore.key")?;
            let capacity = read_u64(&fields[1], "semaphore.capacity")?;
            let holders = read_seq(&fields[2], "semaphore.holders")?
                .iter()
                .map(|holder_val| {
                    let hfields = holder_val.symbol_record_fields("sem-holder", 4).ok_or_else(|| {
                        ReplicatedCoordinationError::SnapshotDecode("expected <sem-holder ...>".into())
                    })?;
                    let holder = read_str(&hfields[0], "sem_holder.id")?;
                    let permits = read_u64(&hfields[1], "sem_holder.permits")?;
                    let fence = RaftFenceToken::from_packed_value(&hfields[2])?;
                    let lease_expires_tick = read_u64(&hfields[3], "sem_holder.lease_expires_tick")?;
                    Ok((holder, ReplicatedSemaphoreGrant {
                        permits,
                        fence,
                        lease_expires_tick,
                    }))
                })
                .collect::<Result<BTreeMap<_, _>, ReplicatedCoordinationError>>()?;
            Ok((key, ReplicatedSemaphoreState { capacity, holders }))
        })
        .collect()
}

pub(super) fn decode_counters(value: &PackedValue) -> Result<BTreeMap<String, i64>, ReplicatedCoordinationError> {
    read_seq(value, "counters")?
        .iter()
        .map(|item| {
            let fields = item
                .symbol_record_fields("counter-entry", 2)
                .ok_or_else(|| ReplicatedCoordinationError::SnapshotDecode("expected <counter-entry ...>".into()))?;
            let key = read_str(&fields[0], "counter.key")?;
            let val = read_i64(&fields[1], "counter.value")?;
            Ok((key, val))
        })
        .collect()
}

pub(super) fn decode_elections(
    value: &PackedValue,
) -> Result<BTreeMap<String, ReplicatedLeaderEntry>, ReplicatedCoordinationError> {
    read_seq(value, "elections")?
        .iter()
        .map(|item| {
            let fields = item
                .symbol_record_fields("election-entry", 4)
                .ok_or_else(|| ReplicatedCoordinationError::SnapshotDecode("expected <election-entry ...>".into()))?;
            let group = read_str(&fields[0], "election.group")?;
            let leader = read_str(&fields[1], "election.leader")?;
            let fence = RaftFenceToken::from_packed_value(&fields[2])?;
            let lease_expires_tick = read_u64(&fields[3], "election.lease_expires_tick")?;
            Ok((group, ReplicatedLeaderEntry {
                leader,
                fence,
                lease_expires_tick,
            }))
        })
        .collect()
}

pub(super) fn decode_fence_hwm(
    value: &PackedValue,
) -> Result<BTreeMap<String, RaftFenceToken>, ReplicatedCoordinationError> {
    read_seq(value, "highest_fence_by_resource")?
        .iter()
        .map(|item| {
            let fields = item
                .symbol_record_fields("fence-hwm", 2)
                .ok_or_else(|| ReplicatedCoordinationError::SnapshotDecode("expected <fence-hwm ...>".into()))?;
            let resource = read_str(&fields[0], "fence_hwm.resource")?;
            let fence = RaftFenceToken::from_packed_value(&fields[1])?;
            Ok((resource, fence))
        })
        .collect()
}

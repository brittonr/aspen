//! Canonical Preserves snapshot encoding and decoding for [`super::ReplicatedCoordinationState`].

mod decode;

use decode::decode_counters;
use decode::decode_elections;
use decode::decode_fence_hwm;
use decode::decode_locks;
use decode::decode_semaphores;
use decode::read_str;
use decode::read_u64;
use molten_preserves_core::build::canonical_hash;
use molten_preserves_core::build::record;
use molten_preserves_core::build::sequence;
use molten_preserves_core::build::string;
use molten_preserves_core::build::u64_value;
use molten_preserves_core::model::PackedValue;
use molten_preserves_core::reader::DecodeLimits;
use molten_preserves_core::reader::decode_canonical;
use molten_preserves_core::writer::encode_canonical;

use super::ReplicatedCoordinationState;
use super::error::ReplicatedCoordinationError;
use super::types::RaftFenceToken;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub const REPLICATED_COORDINATION_SNAPSHOT_SCHEMA: &str = "aspen.replicated-coordination.snapshot.v1";
const REPLICATED_SNAPSHOT_RECORD_LABEL: &str = "replicated-coordination-snapshot-v1";

impl RaftFenceToken {
    pub fn to_packed_value(self) -> PackedValue {
        record("raft-fence-token-v1", vec![
            u64_value(self.term),
            u64_value(self.log_index),
            u64_value(self.sequence),
        ])
    }

    pub fn from_packed_value(value: &PackedValue) -> Result<Self, ReplicatedCoordinationError> {
        let fields = value
            .symbol_record_fields("raft-fence-token-v1", 3)
            .ok_or_else(|| ReplicatedCoordinationError::SnapshotDecode("expected <raft-fence-token-v1 ...>".into()))?;
        Ok(Self {
            term: read_u64(&fields[0], "fence.term")?,
            log_index: read_u64(&fields[1], "fence.log_index")?,
            sequence: read_u64(&fields[2], "fence.sequence")?,
        })
    }
}

impl ReplicatedCoordinationState {
    /// Encode this state into a canonical deterministic [`PackedValue`] snapshot.
    pub fn to_packed_value(&self) -> PackedValue {
        let locks = self
            .locks
            .iter()
            .map(|(key, entry)| {
                record("lock-entry", vec![
                    string(key),
                    string(&entry.owner),
                    entry.fence.to_packed_value(),
                    u64_value(entry.lease_expires_tick),
                ])
            })
            .collect();

        let semaphores = self
            .semaphores
            .iter()
            .map(|(key, sem)| {
                let holders = sem
                    .holders
                    .iter()
                    .map(|(holder, grant)| {
                        record("sem-holder", vec![
                            string(holder),
                            u64_value(grant.permits),
                            grant.fence.to_packed_value(),
                            u64_value(grant.lease_expires_tick),
                        ])
                    })
                    .collect();
                record("semaphore-entry", vec![string(key), u64_value(sem.capacity), sequence(holders)])
            })
            .collect();

        let counters = self
            .counters
            .iter()
            .map(|(key, value)| record("counter-entry", vec![string(key), PackedValue::from(*value)]))
            .collect();

        let elections = self
            .elections
            .iter()
            .map(|(group, entry)| {
                record("election-entry", vec![
                    string(group),
                    string(&entry.leader),
                    entry.fence.to_packed_value(),
                    u64_value(entry.lease_expires_tick),
                ])
            })
            .collect();

        let fences = self
            .highest_fence_by_resource
            .iter()
            .map(|(resource, fence)| record("fence-hwm", vec![string(resource), fence.to_packed_value()]))
            .collect();

        record(REPLICATED_SNAPSHOT_RECORD_LABEL, vec![
            string(REPLICATED_COORDINATION_SNAPSHOT_SCHEMA),
            u64_value(self.last_applied_index),
            u64_value(self.last_applied_term),
            u64_value(self.next_fence_sequence),
            u64_value(self.logical_tick),
            sequence(locks),
            sequence(semaphores),
            sequence(counters),
            sequence(elections),
            sequence(fences),
        ])
    }

    /// Encode this state into canonical packed Preserves bytes for Raft snapshot persistence.
    pub fn encode_canonical(&self) -> Vec<u8> {
        encode_canonical(&self.to_packed_value())
    }

    /// Content-addressed BLAKE3 digest of this state's canonical snapshot.
    pub fn state_hash(&self) -> String {
        canonical_hash(&self.to_packed_value())
    }

    /// Strictly decode canonical snapshot bytes back into an identical
    /// [`ReplicatedCoordinationState`].
    pub fn decode_canonical(bytes: &[u8]) -> Result<Self, ReplicatedCoordinationError> {
        let value = decode_canonical(bytes, &DecodeLimits::IN_MEMORY)
            .map_err(|err| ReplicatedCoordinationError::SnapshotDecode(format!("{err}")))?;
        Self::from_packed_value(&value)
    }

    /// Strictly decode a [`PackedValue`] snapshot into a [`ReplicatedCoordinationState`].
    pub fn from_packed_value(value: &PackedValue) -> Result<Self, ReplicatedCoordinationError> {
        let fields = value.symbol_record_fields(REPLICATED_SNAPSHOT_RECORD_LABEL, 10).ok_or_else(|| {
            ReplicatedCoordinationError::SnapshotDecode(format!("expected <{REPLICATED_SNAPSHOT_RECORD_LABEL} ...>"))
        })?;
        let schema = read_str(&fields[0], "schema")?;
        if schema != REPLICATED_COORDINATION_SNAPSHOT_SCHEMA {
            return Err(ReplicatedCoordinationError::SnapshotDecode(format!("unsupported snapshot schema `{schema}`")));
        }

        let last_applied_index = read_u64(&fields[1], "last_applied_index")?;
        let last_applied_term = read_u64(&fields[2], "last_applied_term")?;
        let next_fence_sequence = read_u64(&fields[3], "next_fence_sequence")?;
        let logical_tick = read_u64(&fields[4], "logical_tick")?;

        let locks = decode_locks(&fields[5])?;
        let semaphores = decode_semaphores(&fields[6])?;
        let counters = decode_counters(&fields[7])?;
        let elections = decode_elections(&fields[8])?;
        let highest_fence_by_resource = decode_fence_hwm(&fields[9])?;

        Ok(Self {
            last_applied_index,
            last_applied_term,
            next_fence_sequence,
            logical_tick,
            locks,
            semaphores,
            counters,
            elections,
            highest_fence_by_resource,
        })
    }
}

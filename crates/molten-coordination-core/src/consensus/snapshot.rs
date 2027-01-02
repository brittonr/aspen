//! Canonical Preserves snapshot encoding and decoding for [`super::ReplicatedControlState`].

mod parse;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub const REPLICATED_COORDINATION_SNAPSHOT_SCHEMA: &str = "aspen.replicated-coordination.snapshot.v1";
const REPLICATED_SNAPSHOT_RECORD_LABEL: &str = "replicated-coordination-snapshot-v1";

impl super::types::RaftFenceToken {
    pub fn to_packed_value(self) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::build::record("raft-fence-token-v1", vec![
            molten_preserves_core::build::u64_value(self.term),
            molten_preserves_core::build::u64_value(self.log_index),
            molten_preserves_core::build::u64_value(self.sequence),
        ])
    }

    pub fn from_packed_value(
        value: &molten_preserves_core::model::PackedValue,
    ) -> Result<Self, super::fault::ReplicatedControlError> {
        let fields = value.symbol_record_fields("raft-fence-token-v1", 3).ok_or_else(|| {
            super::fault::ReplicatedControlError::SnapshotDecode("expected <raft-fence-token-v1 ...>".into())
        })?;
        Ok(Self {
            term: parse::read_u64(&fields[0], "fence.term")?,
            log_index: parse::read_u64(&fields[1], "fence.log_index")?,
            sequence: parse::read_u64(&fields[2], "fence.sequence")?,
        })
    }
}

impl super::ReplicatedControlState {
    /// Encode this state into a canonical deterministic [`PackedValue`] snapshot.
    pub fn to_packed_value(&self) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::build::record(REPLICATED_SNAPSHOT_RECORD_LABEL, vec![
            molten_preserves_core::build::string(REPLICATED_COORDINATION_SNAPSHOT_SCHEMA),
            molten_preserves_core::build::u64_value(self.last_applied_index),
            molten_preserves_core::build::u64_value(self.last_applied_term),
            molten_preserves_core::build::u64_value(self.next_fence_sequence),
            molten_preserves_core::build::u64_value(self.logical_tick),
            molten_preserves_core::build::sequence(self.encode_locks()),
            molten_preserves_core::build::sequence(self.encode_semaphores()),
            molten_preserves_core::build::sequence(self.encode_counters()),
            molten_preserves_core::build::sequence(self.encode_elections()),
            molten_preserves_core::build::sequence(self.encode_fences()),
        ])
    }

    fn encode_locks(&self) -> Vec<molten_preserves_core::model::PackedValue> {
        self.locks
            .iter()
            .map(|(key, entry)| {
                molten_preserves_core::build::record("lock-entry", vec![
                    molten_preserves_core::build::string(key),
                    molten_preserves_core::build::string(&entry.owner),
                    entry.fence.to_packed_value(),
                    molten_preserves_core::build::u64_value(entry.lease_expires_tick),
                ])
            })
            .collect()
    }

    fn encode_semaphores(&self) -> Vec<molten_preserves_core::model::PackedValue> {
        self.semaphores
            .iter()
            .map(|(key, sem)| {
                let holders = sem
                    .holders
                    .iter()
                    .map(|(holder, grant)| {
                        molten_preserves_core::build::record("sem-holder", vec![
                            molten_preserves_core::build::string(holder),
                            molten_preserves_core::build::u64_value(grant.permits),
                            grant.fence.to_packed_value(),
                            molten_preserves_core::build::u64_value(grant.lease_expires_tick),
                        ])
                    })
                    .collect();
                molten_preserves_core::build::record("semaphore-entry", vec![
                    molten_preserves_core::build::string(key),
                    molten_preserves_core::build::u64_value(sem.max_permits),
                    molten_preserves_core::build::sequence(holders),
                ])
            })
            .collect()
    }

    fn encode_counters(&self) -> Vec<molten_preserves_core::model::PackedValue> {
        self.counters
            .iter()
            .map(|(key, value)| {
                molten_preserves_core::build::record("counter-entry", vec![
                    molten_preserves_core::build::string(key),
                    molten_preserves_core::model::PackedValue::from(*value),
                ])
            })
            .collect()
    }

    fn encode_elections(&self) -> Vec<molten_preserves_core::model::PackedValue> {
        self.elections
            .iter()
            .map(|(group, entry)| {
                molten_preserves_core::build::record("election-entry", vec![
                    molten_preserves_core::build::string(group),
                    molten_preserves_core::build::string(&entry.leader),
                    entry.fence.to_packed_value(),
                    molten_preserves_core::build::u64_value(entry.lease_expires_tick),
                ])
            })
            .collect()
    }

    fn encode_fences(&self) -> Vec<molten_preserves_core::model::PackedValue> {
        self.highest_fence_by_resource
            .iter()
            .map(|(resource, fence)| {
                molten_preserves_core::build::record("fence-hwm", vec![
                    molten_preserves_core::build::string(resource),
                    fence.to_packed_value(),
                ])
            })
            .collect()
    }

    /// Encode this state into canonical packed Preserves bytes for Raft snapshot persistence.
    pub fn encode_canonical(&self) -> Vec<u8> {
        molten_preserves_core::writer::encode_canonical(&self.to_packed_value())
    }

    /// Content-addressed BLAKE3 digest of this state's canonical snapshot.
    pub fn state_hash(&self) -> String {
        molten_preserves_core::build::canonical_hash(&self.to_packed_value())
    }

    /// Strictly decode canonical snapshot bytes back into an identical
    /// [`ReplicatedControlState`].
    pub fn decode_canonical(bytes: &[u8]) -> Result<Self, super::fault::ReplicatedControlError> {
        let value = molten_preserves_core::reader::decode_canonical(
            bytes,
            &molten_preserves_core::reader::DecodeLimits::IN_MEMORY,
        )
        .map_err(|err| super::fault::ReplicatedControlError::SnapshotDecode(format!("{err}")))?;
        Self::from_packed_value(&value)
    }

    /// Strictly decode a [`PackedValue`] snapshot into a [`ReplicatedControlState`].
    pub fn from_packed_value(
        value: &molten_preserves_core::model::PackedValue,
    ) -> Result<Self, super::fault::ReplicatedControlError> {
        let fields = value.symbol_record_fields(REPLICATED_SNAPSHOT_RECORD_LABEL, 10).ok_or_else(|| {
            super::fault::ReplicatedControlError::SnapshotDecode(format!(
                "expected <{REPLICATED_SNAPSHOT_RECORD_LABEL} ...>"
            ))
        })?;
        let schema = parse::read_str(&fields[0], "schema")?;
        if schema != REPLICATED_COORDINATION_SNAPSHOT_SCHEMA {
            return Err(super::fault::ReplicatedControlError::SnapshotDecode(format!(
                "unsupported snapshot schema `{schema}`"
            )));
        }

        let last_applied_index = parse::read_u64(&fields[1], "last_applied_index")?;
        let last_applied_term = parse::read_u64(&fields[2], "last_applied_term")?;
        let next_fence_sequence = parse::read_u64(&fields[3], "next_fence_sequence")?;
        let logical_tick = parse::read_u64(&fields[4], "logical_tick")?;

        let locks = parse::decode_locks(&fields[5])?;
        let semaphores = parse::decode_semaphores(&fields[6])?;
        let counters = parse::decode_counters(&fields[7])?;
        let elections = parse::decode_elections(&fields[8])?;
        let highest_fence_by_resource = parse::decode_fence_hwm(&fields[9])?;
        debug_assert_eq!(schema, REPLICATED_COORDINATION_SNAPSHOT_SCHEMA);
        debug_assert_eq!(fields.len(), 10);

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

//! Deterministic fleet-wide Aspen World State index of Flake-Replay and Debug-Snapshot bundles.

use super::hashing::*;
use super::*;

/// Deterministic fleet-wide Aspen World State index of `aspen.mantle.flake-replay-index-entry.v1`
/// and `mantle.debug-snapshot.v1` bundles.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlakeReplayIndex {
    pub schema: alloc::string::String,
    pub records: alloc::collections::BTreeMap<alloc::string::String, FlakeReplayRecord>,
}

impl Default for FlakeReplayIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl FlakeReplayIndex {
    pub fn new() -> Self {
        Self {
            schema: alloc::string::String::from(FLAKE_REPLAY_INDEX_SCHEMA),
            records: alloc::collections::BTreeMap::new(),
        }
    }

    /// Validates and inserts a [`FlakeReplayRecord`]. Re-inserting an identical record for the
    /// same `replay_id` is idempotent; inserting a conflicting record for an existing `replay_id`
    /// fails closed with [`MantleCoordError::DuplicateReplayId`].
    pub fn insert(&mut self, record: FlakeReplayRecord) -> Result<(), MantleCoordError> {
        record.validate()?;
        if let Some(existing) = self.records.get(&record.replay_id) {
            if existing == &record {
                return Ok(());
            }
            return Err(MantleCoordError::DuplicateReplayId(record.replay_id));
        }
        self.records.insert(record.replay_id.clone(), record);
        Ok(())
    }

    /// Builds a validated [`FlakeReplayIndex`] from an iterator of records.
    pub fn from_records(records: impl IntoIterator<Item = FlakeReplayRecord>) -> Result<Self, MantleCoordError> {
        let mut index = Self::new();
        for record in records {
            index.insert(record)?;
        }
        Ok(index)
    }

    pub fn get(&self, replay_id: &str) -> Option<&FlakeReplayRecord> {
        self.records.get(replay_id)
    }

    pub fn count(&self) -> u64 {
        self.records.len() as u64
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Filters indexed replay records by optional `repo` and `host`, returning results sorted
    /// deterministically by `(fabric_time_ms, replay_id)`.
    pub fn filter(&self, repo: Option<&str>, host: Option<&str>) -> alloc::vec::Vec<&FlakeReplayRecord> {
        let mut matches: alloc::vec::Vec<&FlakeReplayRecord> = self
            .records
            .values()
            .filter(|record| {
                repo.is_none_or(|expected| record.repo == expected)
                    && host.is_none_or(|expected| record.host == expected)
            })
            .collect();
        matches.sort_by(|left, right| {
            left.fabric_time_ms.cmp(&right.fabric_time_ms).then_with(|| left.replay_id.cmp(&right.replay_id))
        });
        matches
    }

    /// Deterministic domain-separated BLAKE3 digest covering all records in canonical order.
    pub fn index_digest_blake3(&self) -> alloc::string::String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(FLAKE_REPLAY_INDEX_DIGEST_DOMAIN);
        hasher = hash_len_prefixed_str(hasher, &self.schema);
        hasher.update(&(self.records.len() as u64).to_le_bytes());
        for record in self.records.values() {
            let record_digest = record.record_digest_blake3();
            hasher = hash_len_prefixed_str(hasher, &record_digest);
        }
        alloc::string::String::from(hasher.finalize().to_hex().as_str())
    }
}

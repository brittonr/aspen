//! Flake-Replay / Debug-Snapshot record validation and deterministic digesting.

use super::checks::*;
use super::hashing::*;
use super::*;

/// Aspen-indexed record of an `aspen.mantle.flake-replay-index-entry.v1` or
/// `mantle.debug-snapshot.v1` bundle so failure reproduction bundles are discoverable across the
/// fleet instead of stranded on one host.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlakeReplayRecord {
    pub replay_id: alloc::string::String,
    pub schema: alloc::string::String,
    pub host: alloc::string::String,
    pub repo: alloc::string::String,
    pub rev: alloc::string::String,
    pub target: alloc::string::String,
    pub bundle_blake3: alloc::string::String,
    pub iroh_blob_ticket: alloc::string::String,
    pub fabric_time_ms: u64,
    pub non_claims: alloc::vec::Vec<alloc::string::String>,
}

impl FlakeReplayRecord {
    /// Validates schema allowlist, safe `replay_id` stem, required fields, strict 64-hex
    /// `bundle_blake3`, and well-formed `iroh_blob_ticket`.
    pub fn validate(&self) -> Result<(), MantleCoordError> {
        validate_safe_stem(&self.replay_id, "replay_id")?;
        if !ALLOWED_FLAKE_REPLAY_SCHEMAS.contains(&self.schema.as_str()) {
            return Err(MantleCoordError::InvalidSchema {
                expected: "aspen.mantle.flake-replay-index-entry.v1 or mantle.debug-snapshot.v1",
                actual: self.schema.clone(),
            });
        }
        require_non_empty_clean(&self.host, "host")?;
        require_non_empty_clean(&self.repo, "repo")?;
        require_non_empty_clean(&self.rev, "rev")?;
        require_non_empty_clean(&self.target, "target")?;
        validate_blake3_hex(&self.bundle_blake3, "bundle_blake3")?;
        validate_iroh_blob_ticket(&self.iroh_blob_ticket)?;
        for (index, item) in self.non_claims.iter().enumerate() {
            if item.trim().is_empty() {
                return Err(MantleCoordError::BlankNonClaim { index });
            }
        }
        Ok(())
    }

    /// Deterministic domain-separated BLAKE3 digest of this replay record.
    pub fn record_digest_blake3(&self) -> alloc::string::String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(FLAKE_REPLAY_RECORD_DIGEST_DOMAIN);
        hasher = hash_len_prefixed_str(hasher, &self.replay_id);
        hasher = hash_len_prefixed_str(hasher, &self.schema);
        hasher = hash_len_prefixed_str(hasher, &self.host);
        hasher = hash_len_prefixed_str(hasher, &self.repo);
        hasher = hash_len_prefixed_str(hasher, &self.rev);
        hasher = hash_len_prefixed_str(hasher, &self.target);
        hasher = hash_len_prefixed_str(hasher, &self.bundle_blake3);
        hasher = hash_len_prefixed_str(hasher, &self.iroh_blob_ticket);
        hasher.update(&self.fabric_time_ms.to_le_bytes());
        hasher = hash_str_slice(hasher, &self.non_claims);
        alloc::string::String::from(hasher.finalize().to_hex().as_str())
    }
}

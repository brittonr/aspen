//! Flake-Replay / Debug-Snapshot record validation, Kamacite domain-type parity conversions, and
//! deterministic digesting.
// r[impl molten.kamacite.vein_generated_nostd_domain_types]

pub type KamaciteFlakeReplayRecord = kamacite_core::fleet_domain_types::FlakeReplayRecord;

use super::checks::*;
use super::hashing::*;
use super::*;

/// Aspen-indexed record of an `aspen.mantle.flake-replay-index-entry.v1` or
/// `mantle.debug-snapshot.v1` bundle so failure reproduction bundles are discoverable across the
/// fleet instead of stranded on one host.
///
/// Retains `bundle_blake3: String` for wire/CLI caller compatibility while validating strictly
/// against `kamacite_core::fleet_domain_types::Blake3Hex` and converting losslessly to/from
/// [`KamaciteFlakeReplayRecord`].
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
    /// `bundle_blake3` (matching `kamacite_core::fleet_domain_types::Blake3Hex`), and well-formed
    /// `iroh_blob_ticket`.
    pub fn validate(&self) -> Result<(), MantleCoordError> {
        validate_safe_stem(&self.replay_id, molten_preserves_core::view::FieldLabel("replay_id"))?;
        if !ALLOWED_FLAKE_REPLAY_SCHEMAS.contains(&self.schema.as_str()) {
            return Err(MantleCoordError::InvalidSchema {
                expected: "aspen.mantle.flake-replay-index-entry.v1 or mantle.debug-snapshot.v1",
                actual: self.schema.clone(),
            });
        }
        require_non_empty_clean(&self.host, molten_preserves_core::view::FieldLabel("host"))?;
        require_non_empty_clean(&self.repo, molten_preserves_core::view::FieldLabel("repo"))?;
        require_non_empty_clean(&self.rev, molten_preserves_core::view::FieldLabel("rev"))?;
        require_non_empty_clean(&self.target, molten_preserves_core::view::FieldLabel("target"))?;
        validate_blake3_hex(&self.bundle_blake3, molten_preserves_core::view::FieldLabel("bundle_blake3"))?;
        if !kamacite_core::fleet_domain_types::Blake3Hex::is_valid(&self.bundle_blake3) {
            return Err(MantleCoordError::InvalidHexDigest {
                field: "bundle_blake3",
                detail: kamacite_core::fleet_domain_types::Blake3Hex::PATTERN,
            });
        }
        validate_iroh_blob_ticket(&self.iroh_blob_ticket)?;
        for (index, item) in self.non_claims.iter().enumerate() {
            if item.trim().is_empty() {
                return Err(MantleCoordError::BlankNonClaim { index });
            }
        }
        debug_assert!(ALLOWED_FLAKE_REPLAY_SCHEMAS.contains(&self.schema.as_str()));
        debug_assert!(kamacite_core::fleet_domain_types::Blake3Hex::is_valid(&self.bundle_blake3));
        Ok(())
    }

    /// Converts a validated record into the canonical Kamacite `#![no_std]`
    /// [`KamaciteFlakeReplayRecord`] carrying a typed `Blake3Hex` digest.
    pub fn to_kamacite(&self) -> Result<KamaciteFlakeReplayRecord, MantleCoordError> {
        self.validate()?;
        let bundle_blake3 =
            kamacite_core::fleet_domain_types::Blake3Hex::new(self.bundle_blake3.clone()).map_err(|error| {
                MantleCoordError::InvalidHexDigest {
                    field: "bundle_blake3",
                    detail: error.pattern,
                }
            })?;
        debug_assert!(!self.replay_id.is_empty());
        debug_assert!(!self.iroh_blob_ticket.is_empty());
        Ok(KamaciteFlakeReplayRecord {
            replay_id: self.replay_id.clone(),
            schema: self.schema.clone(),
            host: self.host.clone(),
            repo: self.repo.clone(),
            rev: self.rev.clone(),
            target: self.target.clone(),
            bundle_blake3,
            iroh_blob_ticket: self.iroh_blob_ticket.clone(),
            fabric_time_ms: self.fabric_time_ms,
            non_claims: self.non_claims.clone(),
        })
    }

    /// Projects a canonical Kamacite [`KamaciteFlakeReplayRecord`] into Aspen's
    /// [`FlakeReplayRecord`].
    #[must_use]
    pub fn from_kamacite(record: KamaciteFlakeReplayRecord) -> Self {
        Self {
            replay_id: record.replay_id,
            schema: record.schema,
            host: record.host,
            repo: record.repo,
            rev: record.rev,
            target: record.target,
            bundle_blake3: record.bundle_blake3.into_inner(),
            iroh_blob_ticket: record.iroh_blob_ticket,
            fabric_time_ms: record.fabric_time_ms,
            non_claims: record.non_claims,
        }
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

impl TryFrom<&FlakeReplayRecord> for KamaciteFlakeReplayRecord {
    type Error = MantleCoordError;

    fn try_from(record: &FlakeReplayRecord) -> Result<Self, Self::Error> {
        record.to_kamacite()
    }
}

impl TryFrom<FlakeReplayRecord> for KamaciteFlakeReplayRecord {
    type Error = MantleCoordError;

    fn try_from(record: FlakeReplayRecord) -> Result<Self, Self::Error> {
        record.to_kamacite()
    }
}

impl From<KamaciteFlakeReplayRecord> for FlakeReplayRecord {
    fn from(record: KamaciteFlakeReplayRecord) -> Self {
        Self::from_kamacite(record)
    }
}

impl From<&KamaciteFlakeReplayRecord> for FlakeReplayRecord {
    fn from(record: &KamaciteFlakeReplayRecord) -> Self {
        Self::from_kamacite(record.clone())
    }
}

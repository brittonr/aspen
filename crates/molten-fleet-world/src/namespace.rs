//! Canonical fleet Prolly-Tree namespace keys and typed records.
//!
//! Every entry stored in the unified fleet Prolly-Tree falls under one of six
//! strictly typed, content-addressed canonical paths:
//! - `fleet/hosts/<host>/desired-gen`
//! - `fleet/hosts/<host>/blessed-gen`
//! - `fleet/claims/<claim_id>`
//! - `fleet/vault/catalog-root`
//! - `fleet/peers/<host>`
//! - `fleet/cas-roots/<host>`

use std::collections::BTreeSet;

use molten_core::prolly_map::MAX_KEY_BYTES;
use molten_core::prolly_map::MAX_VALUE_BYTES;
use serde::Deserialize;
use serde::Serialize;

use crate::digest::DigestRef;
use crate::digest::EndpointIdHex;
use crate::digest::LanIpv4;
use crate::error::FleetWorldError;

/// Maximum length of a canonical host identifier (keeps `fleet/hosts/<host>/desired-gen` <= 64
/// bytes).
pub const MAX_HOST_NAME_LEN: usize = 36;
/// Maximum length of a canonical claim identifier (keeps `fleet/claims/<claim_id>` <= 64 bytes).
pub const MAX_CLAIM_ID_LEN: usize = 48;
/// Maximum number of unit scopes attached to a single claim record.
pub const MAX_CLAIM_UNIT_SCOPES: usize = 16;
/// Maximum byte length of a single unit scope string.
pub const MAX_UNIT_SCOPE_LEN: usize = 64;
/// Canonical Vault catalog-root key.
pub const VAULT_CATALOG_ROOT_KEY: &str = "fleet/vault/catalog-root";

/// Typed canonical key in the unified fleet Prolly-Tree namespace.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FleetNamespaceKey {
    HostDesiredGen(String),
    HostBlessedGen(String),
    Claim(String),
    VaultCatalogRoot,
    Peer(String),
    CasRoot(String),
}

impl FleetNamespaceKey {
    /// Build a `fleet/hosts/<host>/desired-gen` key after validating `<host>`.
    pub fn host_desired_gen(host: impl Into<String>) -> Result<Self, FleetWorldError> {
        let host = host.into();
        validate_host_name(&host)?;
        Ok(Self::HostDesiredGen(host))
    }

    /// Build a `fleet/hosts/<host>/blessed-gen` key after validating `<host>`.
    pub fn host_blessed_gen(host: impl Into<String>) -> Result<Self, FleetWorldError> {
        let host = host.into();
        validate_host_name(&host)?;
        Ok(Self::HostBlessedGen(host))
    }

    /// Build a `fleet/claims/<claim_id>` key after validating `<claim_id>`.
    pub fn claim(claim_id: impl Into<String>) -> Result<Self, FleetWorldError> {
        let claim_id = claim_id.into();
        validate_claim_id(&claim_id)?;
        Ok(Self::Claim(claim_id))
    }

    /// Build a `fleet/peers/<host>` key after validating `<host>`.
    pub fn peer(host: impl Into<String>) -> Result<Self, FleetWorldError> {
        let host = host.into();
        validate_host_name(&host)?;
        Ok(Self::Peer(host))
    }

    /// Build a `fleet/cas-roots/<host>` key after validating `<host>`.
    pub fn cas_root(host: impl Into<String>) -> Result<Self, FleetWorldError> {
        let host = host.into();
        validate_host_name(&host)?;
        Ok(Self::CasRoot(host))
    }

    /// Render the canonical UTF-8 key path.
    pub fn to_key_string(&self) -> String {
        match self {
            Self::HostDesiredGen(host) => format!("fleet/hosts/{host}/desired-gen"),
            Self::HostBlessedGen(host) => format!("fleet/hosts/{host}/blessed-gen"),
            Self::Claim(claim_id) => format!("fleet/claims/{claim_id}"),
            Self::VaultCatalogRoot => VAULT_CATALOG_ROOT_KEY.to_string(),
            Self::Peer(host) => format!("fleet/peers/{host}"),
            Self::CasRoot(host) => format!("fleet/cas-roots/{host}"),
        }
    }

    /// Render the canonical Prolly-Tree key bytes.
    pub fn to_key_bytes(&self) -> Vec<u8> {
        self.to_key_string().into_bytes()
    }

    /// Parse and strictly validate a canonical fleet namespace key from raw bytes.
    pub fn parse_bytes(raw: &[u8]) -> Result<Self, FleetWorldError> {
        if raw.is_empty() || raw.len() > MAX_KEY_BYTES as usize {
            return Err(FleetWorldError::InvalidNamespaceKey {
                key: String::from_utf8_lossy(raw).into_owned(),
                detail: format!("key byte length {} out of bounds (1..={MAX_KEY_BYTES})", raw.len()),
            });
        }
        let text = core::str::from_utf8(raw).map_err(|_| FleetWorldError::InvalidNamespaceKey {
            key: hex::encode(raw),
            detail: "key is not valid UTF-8".to_string(),
        })?;
        Self::parse(text)
    }

    /// Parse and strictly validate a canonical fleet namespace key string.
    pub fn parse(key: &str) -> Result<Self, FleetWorldError> {
        if key.is_empty() || key.len() > MAX_KEY_BYTES as usize {
            return Err(FleetWorldError::InvalidNamespaceKey {
                key: key.to_string(),
                detail: format!("key length {} out of bounds (1..={MAX_KEY_BYTES})", key.len()),
            });
        }
        if key == VAULT_CATALOG_ROOT_KEY {
            return Ok(Self::VaultCatalogRoot);
        }
        let segments: Vec<&str> = key.split('/').collect();
        match segments.as_slice() {
            ["fleet", "hosts", host, "desired-gen"] => Self::host_desired_gen(*host),
            ["fleet", "hosts", host, "blessed-gen"] => Self::host_blessed_gen(*host),
            ["fleet", "claims", claim_id] => Self::claim(*claim_id),
            ["fleet", "peers", host] => Self::peer(*host),
            ["fleet", "cas-roots", host] => Self::cas_root(*host),
            _ => Err(FleetWorldError::InvalidNamespaceKey {
                key: key.to_string(),
                detail: "key does not match any canonical fleet namespace path".to_string(),
            }),
        }
    }
}

/// Desired or blessed OS/system generation pointer for a fleet host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostGenerationRecord {
    pub host: String,
    pub generation_id: String,
    pub generation_seq: u64,
    pub generation_digest: DigestRef,
    pub proof_bundle_digest: DigestRef,
    pub updated_epoch: u64,
}

impl HostGenerationRecord {
    /// Validate invariants for a host generation record.
    pub fn validate(&self, expected_host: &str) -> Result<(), FleetWorldError> {
        validate_host_name(&self.host)?;
        if self.host != expected_host {
            return Err(FleetWorldError::InvalidNamespaceKey {
                key: format!("fleet/hosts/{expected_host}"),
                detail: format!("record host `{}` does not match key host `{expected_host}`", self.host),
            });
        }
        if self.generation_id.is_empty() || self.generation_id.len() > 96 {
            return Err(FleetWorldError::CodecError("generation_id must be 1..=96 ASCII bytes".to_string()));
        }
        if !self
            .generation_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
        {
            return Err(FleetWorldError::CodecError(format!(
                "generation_id `{}` contains disallowed characters",
                self.generation_id
            )));
        }
        if self.generation_seq == 0 {
            return Err(FleetWorldError::CodecError("generation_seq must be >= 1".to_string()));
        }
        DigestRef::parse_nonzero("generation_digest", self.generation_digest.as_str())?;
        DigestRef::parse_nonzero("proof_bundle_digest", self.proof_bundle_digest.as_str())?;
        Ok(())
    }
}

/// Fenced coordination claim record stored at `fleet/claims/<claim_id>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FleetClaimRecord {
    pub claim_id: String,
    pub fencing_token: u64,
    pub holder: String,
    pub lease_expiry_epoch: u64,
    pub unit_scopes: BTreeSet<String>,
}

impl FleetClaimRecord {
    /// Validate claim record fields and bounds.
    pub fn validate(&self, expected_claim_id: &str) -> Result<(), FleetWorldError> {
        validate_claim_id(&self.claim_id)?;
        if self.claim_id != expected_claim_id {
            return Err(FleetWorldError::InvalidNamespaceKey {
                key: format!("fleet/claims/{expected_claim_id}"),
                detail: format!(
                    "record claim_id `{}` does not match key claim_id `{expected_claim_id}`",
                    self.claim_id
                ),
            });
        }
        if self.fencing_token == 0 {
            return Err(FleetWorldError::ClaimRejected {
                code: "zero-fencing-token",
                detail: "fencing_token must be >= 1".to_string(),
            });
        }
        if self.holder.is_empty()
            || self.holder.len() > 64
            || !self
                .holder
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'@' | b':'))
        {
            return Err(FleetWorldError::ClaimRejected {
                code: "invalid-holder",
                detail: format!("invalid claim holder `{}`", self.holder),
            });
        }
        if self.unit_scopes.is_empty() || self.unit_scopes.len() > MAX_CLAIM_UNIT_SCOPES {
            return Err(FleetWorldError::ClaimRejected {
                code: "invalid-unit-scopes",
                detail: format!(
                    "unit_scopes count {} out of bounds (1..={MAX_CLAIM_UNIT_SCOPES})",
                    self.unit_scopes.len()
                ),
            });
        }
        for scope in &self.unit_scopes {
            if scope.is_empty()
                || scope.len() > MAX_UNIT_SCOPE_LEN
                || scope.contains("..")
                || !scope
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'/' | b' '))
            {
                return Err(FleetWorldError::ClaimRejected {
                    code: "invalid-unit-scope",
                    detail: format!("invalid unit scope `{scope}`"),
                });
            }
        }
        Ok(())
    }

    /// Whether this claim is active (not yet expired) at `current_epoch`.
    pub const fn is_active_at(&self, current_epoch: u64) -> bool {
        self.lease_expiry_epoch > current_epoch
    }
}

/// Content-addressed BLAKE3 digest of the replicated encrypted Vault catalog
/// (`fleet/vault/catalog-root`).
///
/// Zero plaintext secret material or raw KEK bytes are ever permitted in this record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VaultCatalogRootRecord {
    pub catalog_root: DigestRef,
    pub catalog_epoch: u64,
    pub catalog_version: u64,
    pub encrypted_entry_count: u64,
}

impl VaultCatalogRootRecord {
    /// Validate that the catalog root is a non-zero canonical BLAKE3 digest with zero plaintext.
    pub fn validate(&self) -> Result<(), FleetWorldError> {
        DigestRef::parse_nonzero("vault.catalog_root", self.catalog_root.as_str()).map_err(|err| {
            FleetWorldError::VaultPlaintextForbidden(format!(
                "fleet/vault/catalog-root must be a non-zero canonical blake3 digest: {err}"
            ))
        })?;
        Ok(())
    }
}

/// Direct RFC1918 LAN peer identity record stored at `fleet/peers/<host>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FleetPeerRecord {
    pub host: String,
    pub lan_ipv4: LanIpv4,
    pub kiln_endpoint_id: EndpointIdHex,
    pub mantle_endpoint_id: EndpointIdHex,
    pub role: String,
    pub raft_voter: bool,
    pub vault_port: u16,
}

impl FleetPeerRecord {
    /// Strictly validate direct-LAN RFC1918 IPv4 (rejecting Tailscale CGNAT `100.64.0.0/10`)
    /// and 64-hex Ed25519 Kiln & Mantle EndpointIds.
    pub fn validate(&self, expected_host: &str) -> Result<(), FleetWorldError> {
        validate_host_name(&self.host)?;
        if self.host != expected_host {
            return Err(FleetWorldError::InvalidNamespaceKey {
                key: format!("fleet/peers/{expected_host}"),
                detail: format!("peer host `{}` does not match key host `{expected_host}`", self.host),
            });
        }
        // Re-validate even after deserialization so tampered snapshots cannot smuggle CGNAT/bad keys.
        let _ = LanIpv4::parse(self.lan_ipv4.as_str())?;
        let _ = EndpointIdHex::parse("kiln_endpoint_id", self.kiln_endpoint_id.as_str())?;
        let _ = EndpointIdHex::parse("mantle_endpoint_id", self.mantle_endpoint_id.as_str())?;
        if self.role.is_empty()
            || self.role.len() > 48
            || !self
                .role
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'+' | b'_'))
        {
            return Err(FleetWorldError::CodecError(format!("invalid peer role `{}`", self.role)));
        }
        if self.vault_port == 0 {
            return Err(FleetWorldError::CodecError("peer vault_port must be non-zero".to_string()));
        }
        Ok(())
    }
}

/// Mantle CAS content root digest for a fleet host (`fleet/cas-roots/<host>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CasRootRecord {
    pub host: String,
    pub cas_root: DigestRef,
    pub updated_epoch: u64,
}

impl CasRootRecord {
    /// Validate host binding and non-zero canonical BLAKE3 digest.
    pub fn validate(&self, expected_host: &str) -> Result<(), FleetWorldError> {
        validate_host_name(&self.host)?;
        if self.host != expected_host {
            return Err(FleetWorldError::InvalidNamespaceKey {
                key: format!("fleet/cas-roots/{expected_host}"),
                detail: format!("cas root host `{}` does not match key host `{expected_host}`", self.host),
            });
        }
        DigestRef::parse_nonzero("cas_root", self.cas_root.as_str())?;
        Ok(())
    }
}

/// Typed decoded value corresponding to a [`FleetNamespaceKey`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FleetRecord {
    HostDesiredGen(HostGenerationRecord),
    HostBlessedGen(HostGenerationRecord),
    Claim(FleetClaimRecord),
    VaultCatalogRoot(VaultCatalogRootRecord),
    Peer(FleetPeerRecord),
    CasRoot(CasRootRecord),
}

impl FleetRecord {
    /// Return the canonical [`FleetNamespaceKey`] for this record.
    pub fn key(&self) -> Result<FleetNamespaceKey, FleetWorldError> {
        match self {
            Self::HostDesiredGen(record) => FleetNamespaceKey::host_desired_gen(&record.host),
            Self::HostBlessedGen(record) => FleetNamespaceKey::host_blessed_gen(&record.host),
            Self::Claim(record) => FleetNamespaceKey::claim(&record.claim_id),
            Self::VaultCatalogRoot(_) => Ok(FleetNamespaceKey::VaultCatalogRoot),
            Self::Peer(record) => FleetNamespaceKey::peer(&record.host),
            Self::CasRoot(record) => FleetNamespaceKey::cas_root(&record.host),
        }
    }

    /// Validate all invariants of this record against its key, then encode to canonical JSON bytes
    /// bounded by `molten_core::prolly_map::MAX_VALUE_BYTES`.
    pub fn encode_canonical(&self) -> Result<Vec<u8>, FleetWorldError> {
        let key = self.key()?;
        self.validate_for_key(&key)?;
        let bytes = match self {
            Self::HostDesiredGen(record) | Self::HostBlessedGen(record) => serde_json::to_vec(record),
            Self::Claim(record) => serde_json::to_vec(record),
            Self::VaultCatalogRoot(record) => serde_json::to_vec(record),
            Self::Peer(record) => serde_json::to_vec(record),
            Self::CasRoot(record) => serde_json::to_vec(record),
        }
        .map_err(|err| FleetWorldError::CodecError(err.to_string()))?;
        if bytes.len() > MAX_VALUE_BYTES as usize {
            return Err(FleetWorldError::CodecError(format!(
                "encoded record size {} exceeds Prolly MAX_VALUE_BYTES ({MAX_VALUE_BYTES})",
                bytes.len()
            )));
        }
        Ok(bytes)
    }

    /// Decode and strictly validate a canonical value from Prolly-Tree bytes for `key`.
    pub fn decode_canonical(key: &FleetNamespaceKey, bytes: &[u8]) -> Result<Self, FleetWorldError> {
        if bytes.is_empty() || bytes.len() > MAX_VALUE_BYTES as usize {
            return Err(FleetWorldError::CodecError(format!(
                "encoded value byte length {} out of bounds (1..={MAX_VALUE_BYTES})",
                bytes.len()
            )));
        }
        let record = match key {
            FleetNamespaceKey::HostDesiredGen(_) => {
                let decoded: HostGenerationRecord =
                    serde_json::from_slice(bytes).map_err(|err| FleetWorldError::CodecError(err.to_string()))?;
                Self::HostDesiredGen(decoded)
            }
            FleetNamespaceKey::HostBlessedGen(_) => {
                let decoded: HostGenerationRecord =
                    serde_json::from_slice(bytes).map_err(|err| FleetWorldError::CodecError(err.to_string()))?;
                Self::HostBlessedGen(decoded)
            }
            FleetNamespaceKey::Claim(_) => {
                let decoded: FleetClaimRecord =
                    serde_json::from_slice(bytes).map_err(|err| FleetWorldError::CodecError(err.to_string()))?;
                Self::Claim(decoded)
            }
            FleetNamespaceKey::VaultCatalogRoot => {
                let decoded: VaultCatalogRootRecord = serde_json::from_slice(bytes).map_err(|err| {
                    FleetWorldError::VaultPlaintextForbidden(format!(
                        "fleet/vault/catalog-root rejected malformed or unexpected fields: {err}"
                    ))
                })?;
                Self::VaultCatalogRoot(decoded)
            }
            FleetNamespaceKey::Peer(_) => {
                let decoded: FleetPeerRecord =
                    serde_json::from_slice(bytes).map_err(|err| FleetWorldError::CodecError(err.to_string()))?;
                Self::Peer(decoded)
            }
            FleetNamespaceKey::CasRoot(_) => {
                let decoded: CasRootRecord =
                    serde_json::from_slice(bytes).map_err(|err| FleetWorldError::CodecError(err.to_string()))?;
                Self::CasRoot(decoded)
            }
        };
        record.validate_for_key(key)?;
        Ok(record)
    }

    /// Validate that `self` matches `key` and passes all domain invariants.
    pub fn validate_for_key(&self, key: &FleetNamespaceKey) -> Result<(), FleetWorldError> {
        match (key, self) {
            (FleetNamespaceKey::HostDesiredGen(host), Self::HostDesiredGen(record))
            | (FleetNamespaceKey::HostBlessedGen(host), Self::HostBlessedGen(record)) => record.validate(host),
            (FleetNamespaceKey::Claim(claim_id), Self::Claim(record)) => record.validate(claim_id),
            (FleetNamespaceKey::VaultCatalogRoot, Self::VaultCatalogRoot(record)) => record.validate(),
            (FleetNamespaceKey::Peer(host), Self::Peer(record)) => record.validate(host),
            (FleetNamespaceKey::CasRoot(host), Self::CasRoot(record)) => record.validate(host),
            _ => Err(FleetWorldError::InvalidNamespaceKey {
                key: key.to_key_string(),
                detail: "record variant does not match namespace key".to_string(),
            }),
        }
    }
}

/// Returns true iff two Kiln-style unit scopes overlap hierarchically on `/`-delimited path
/// components.
///
/// Supports both `<target> <path>` scopes (for example `kiln crates` vs `kiln crates/foo`, or
/// whole-target `kiln .`) and bare path scopes (`repo/unit-1` vs `repo/unit-1/sub`). Component
/// comparison prevents false collisions like `crates/foo` vs `crates/foobar`.
pub fn unit_scopes_overlap(left: &str, right: &str) -> bool {
    let (left_target, left_path) = split_scope_target_and_path(left);
    let (right_target, right_path) = split_scope_target_and_path(right);
    if left_target != right_target {
        return false;
    }
    if left_path == "." || right_path == "." {
        return true;
    }
    let left_parts: Vec<&str> = left_path.split('/').filter(|seg| !seg.is_empty() && *seg != ".").collect();
    let right_parts: Vec<&str> = right_path.split('/').filter(|seg| !seg.is_empty() && *seg != ".").collect();
    if left_parts.is_empty() || right_parts.is_empty() {
        return true;
    }
    left_parts.starts_with(&right_parts) || right_parts.starts_with(&left_parts)
}

fn split_scope_target_and_path(scope: &str) -> (&str, &str) {
    let trimmed = scope.trim();
    match trimmed.split_once(' ') {
        Some((target, rest)) => (target.trim(), rest.trim()),
        None => ("", trimmed),
    }
}

/// Validate a canonical fleet host identifier (lowercase ASCII hostname segments, `1..=36` bytes).
pub fn validate_host_name(host: &str) -> Result<(), FleetWorldError> {
    if host.is_empty() || host.len() > MAX_HOST_NAME_LEN {
        return Err(FleetWorldError::InvalidNamespaceKey {
            key: host.to_string(),
            detail: format!("host name length {} out of bounds (1..={MAX_HOST_NAME_LEN})", host.len()),
        });
    }
    if host.starts_with('-') || host.ends_with('-') {
        return Err(FleetWorldError::InvalidNamespaceKey {
            key: host.to_string(),
            detail: "host name must not start or end with `-`".to_string(),
        });
    }
    if !host.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-') {
        return Err(FleetWorldError::InvalidNamespaceKey {
            key: host.to_string(),
            detail: "host name must contain only lowercase ASCII letters, digits, and `-`".to_string(),
        });
    }
    Ok(())
}

/// Validate a canonical fleet claim identifier (`1..=48` bytes, safe ASCII identifier).
pub fn validate_claim_id(claim_id: &str) -> Result<(), FleetWorldError> {
    if claim_id.is_empty() || claim_id.len() > MAX_CLAIM_ID_LEN {
        return Err(FleetWorldError::InvalidNamespaceKey {
            key: claim_id.to_string(),
            detail: format!("claim id length {} out of bounds (1..={MAX_CLAIM_ID_LEN})", claim_id.len()),
        });
    }
    if claim_id == "." || claim_id == ".." {
        return Err(FleetWorldError::InvalidNamespaceKey {
            key: claim_id.to_string(),
            detail: "claim id must not be a path traversal segment".to_string(),
        });
    }
    if !claim_id
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return Err(FleetWorldError::InvalidNamespaceKey {
            key: claim_id.to_string(),
            detail: "claim id must contain only lowercase ASCII letters, digits, `-`, `_`, or `.`".to_string(),
        });
    }
    Ok(())
}

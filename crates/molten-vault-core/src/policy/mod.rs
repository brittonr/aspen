//! Secret access policies and zeroizing key/plaintext containers.

mod records;

pub use records::*;

/// Maximum number of distinct secrets stored in one catalog.
pub const MAX_SECRETS: u64 = 4_096;
/// Maximum number of entries in an ACL machine or unit set.
pub const MAX_ACL_ENTRIES: u64 = 256;
/// Maximum plaintext size per secret (1 MiB).
pub const MAX_PLAINTEXT_BYTES: u64 = 1_048_576;
/// Bounded ring-buffer size for secret audit events.
pub const MAX_AUDIT_EVENTS: u64 = 4_096;
/// Default secret lease duration in seconds (1 hour).
pub const DEFAULT_LEASE_SECS: u64 = 3_600;
/// Maximum permitted secret lease duration in seconds (30 days).
pub const MAX_LEASE_SECS: u64 = 30 * 86_400;

/// Fail-closed access control list governing which machines and systemd/workload units may fetch a
/// secret, and how long it may be leased or cached.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecretAcl {
    pub allowed_machines: alloc::collections::BTreeSet<alloc::string::String>,
    pub allowed_units: alloc::collections::BTreeSet<alloc::string::String>,
    pub max_lease_secs: u64,
    pub allow_offline_cache: bool,
}

impl SecretAcl {
    /// Validate ACL bounds and identifiers against the target secret scope.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] if unit list is empty, bounds are
    /// exceeded, or any identifier is invalid.
    pub fn validate(
        &self,
        scope: &crate::identity::SecretScope,
    ) -> core::result::Result<(), crate::identity::SecretError> {
        if self.allowed_units.is_empty() || (self.allowed_units.len() as u64) > MAX_ACL_ENTRIES {
            return Err(crate::identity::SecretError::validation(
                "acl.allowed_units must contain between 1 and 256 unit names",
            ));
        }
        if (self.allowed_machines.len() as u64) > MAX_ACL_ENTRIES {
            return Err(crate::identity::SecretError::validation(
                "acl.allowed_machines must contain at most 256 machine names",
            ));
        }
        if matches!(scope, crate::identity::SecretScope::Shared) && self.allowed_machines.is_empty() {
            return Err(crate::identity::SecretError::validation(
                "shared secret acl.allowed_machines must list at least one machine",
            ));
        }
        for machine in &self.allowed_machines {
            crate::identity::validate_slug(crate::identity::FieldName("acl.allowed_machines"), machine)?;
        }
        for unit in &self.allowed_units {
            crate::identity::validate_unit_name(unit)?;
        }
        if self.max_lease_secs == 0 || self.max_lease_secs > MAX_LEASE_SECS {
            return Err(crate::identity::SecretError::validation("acl.max_lease_secs must be between 1 and 2592000"));
        }
        debug_assert!(!self.allowed_units.is_empty());
        debug_assert!(self.max_lease_secs > 0 && self.max_lease_secs <= MAX_LEASE_SECS);
        Ok(())
    }
}

/// Zeroizing secret plaintext container.
///
/// Intentionally does NOT implement `Serialize` or `Display`, and its `Debug` implementation
/// always redacts the underlying bytes.
#[derive(Clone)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(zeroize::Zeroize)]
#[derive(zeroize::ZeroizeOnDrop)]
pub struct SecretPlaintext(alloc::vec::Vec<u8>);

impl SecretPlaintext {
    /// Wrap raw plaintext bytes.
    #[must_use]
    pub const fn new(bytes: alloc::vec::Vec<u8>) -> Self {
        Self(bytes)
    }

    /// Borrow the plaintext bytes for immediate cryptographic or wire use.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// Byte length of the plaintext.
    #[must_use]
    pub fn byte_len(&self) -> u64 {
        self.0.len() as u64
    }

    /// True if the plaintext is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl core::fmt::Debug for SecretPlaintext {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("SecretPlaintext([REDACTED])")
    }
}

/// 32-byte Cluster Key Encryption Key (KEK) used to wrap/unwrap per-secret DEKs.
///
/// Zeroizes key material on drop, redacts `Debug`, and omits `Serialize`.
#[derive(Clone)]
#[derive(zeroize::Zeroize)]
#[derive(zeroize::ZeroizeOnDrop)]
pub struct ClusterKek([u8; crate::crypto::CLUSTER_KEK_BYTES_USIZE]);

impl ClusterKek {
    /// Construct from 32 raw bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; crate::crypto::CLUSTER_KEK_BYTES_USIZE]) -> Self {
        Self(bytes)
    }

    /// Decode a KEK from either 32 raw bytes or a 64-character lowercase hex string (with optional
    /// surrounding ASCII whitespace).
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] if the key material is malformed or
    /// all-zero.
    pub fn from_raw_or_hex(raw: &[u8]) -> core::result::Result<Self, crate::identity::SecretError> {
        let key_bytes = if raw.len() == crate::crypto::CLUSTER_KEK_BYTES_USIZE {
            let mut buf = [0_u8; crate::crypto::CLUSTER_KEK_BYTES_USIZE];
            buf.copy_from_slice(raw);
            buf
        } else {
            let text = core::str::from_utf8(raw)
                .map_err(|_| {
                    crate::identity::SecretError::validation(
                        "cluster KEK must be 32 raw bytes or 64 lowercase hex characters",
                    )
                })?
                .trim();
            crate::identity::encoding::decode_hex_32(text)?
        };
        if key_bytes.iter().all(|&b| b == 0) {
            return Err(crate::identity::SecretError::validation("cluster KEK must not be all-zero"));
        }
        debug_assert!(!key_bytes.iter().all(|&b| b == 0));
        debug_assert_eq!(key_bytes.len(), crate::crypto::CLUSTER_KEK_BYTES_USIZE);
        Ok(Self(key_bytes))
    }

    /// Borrow the 32-byte KEK material.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; crate::crypto::CLUSTER_KEK_BYTES_USIZE] {
        &self.0
    }

    /// Encode the KEK as a 64-character lowercase hexadecimal string.
    #[must_use]
    pub fn to_hex(&self) -> alloc::string::String {
        crate::identity::encoding::encode_lower_hex(&self.0)
    }
}

impl core::fmt::Debug for ClusterKek {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ClusterKek([REDACTED])")
    }
}

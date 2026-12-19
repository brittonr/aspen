//! Deterministic, clock-injected ephemeral scoped leases and rotation-due selection for Aspen
//! Vault Authority.
//!
//! Pure `#![no_std]`: zero ambient clocks, zero ambient RNG, zero plaintext material.

/// Schema identifier embedded in serialized [`VaultLease`] records.
pub const VAULT_LEASE_SCHEMA: &str = "aspen.vault-lease.v1";
/// Maximum number of active leases tracked in a single [`crate::ledger::SecretCatalog`].
pub const MAX_ACTIVE_LEASES: u64 = 16_384;

const LEASE_ID_DOMAIN: &[u8] = b"aspen.vault.lease-id.v1\0";

/// Ephemeral scoped secret lease bound to `(secret_id, secret_version, machine, unit)` with
/// explicit clock-injected `[issued_ms, expires_ms)` validity window.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VaultLease {
    pub schema: alloc::string::String,
    pub lease_id: alloc::string::String,
    pub secret_id: crate::identity::SecretId,
    pub secret_version: u64,
    pub machine: alloc::string::String,
    pub unit: alloc::string::String,
    pub issued_ms: u64,
    pub expires_ms: u64,
    pub ttl_secs: u64,
    pub revoked: bool,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revoked_ms: Option<u64>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revoke_reason: Option<alloc::string::String>,
}

impl VaultLease {
    /// Validate structural invariants of this lease record.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] if any schema tag, identifier,
    /// version, TTL, or expiration bound is invalid.
    pub fn validate(&self) -> core::result::Result<(), crate::identity::SecretError> {
        if self.schema != VAULT_LEASE_SCHEMA {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "unsupported lease schema `{}` (expected `{VAULT_LEASE_SCHEMA}`)",
                self.schema
            )));
        }
        crate::identity::validate_slug("lease.lease_id", &self.lease_id)?;
        self.secret_id.validate()?;
        if self.secret_version == 0 {
            return Err(crate::identity::SecretError::validation("lease.secret_version must be >= 1"));
        }
        crate::identity::validate_slug("lease.machine", &self.machine)?;
        crate::identity::validate_unit_name(&self.unit)?;
        if self.ttl_secs == 0 || self.ttl_secs > crate::policy::MAX_LEASE_SECS {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "lease.ttl_secs must be between 1 and {}",
                crate::policy::MAX_LEASE_SECS
            )));
        }
        let expected_expires = self.issued_ms.saturating_add(self.ttl_secs.saturating_mul(1_000));
        if self.expires_ms != expected_expires || self.expires_ms <= self.issued_ms {
            return Err(crate::identity::SecretError::validation(
                "lease.expires_ms must equal issued_ms + ttl_secs * 1000",
            ));
        }
        if let Some(ref reason) = self.revoke_reason {
            crate::identity::validate_reason(reason)?;
        }
        Ok(())
    }

    /// True if this lease is neither revoked nor expired at `now_ms`.
    #[must_use]
    pub const fn is_active_at(&self, now_ms: u64) -> bool {
        !self.revoked && now_ms < self.expires_ms
    }
}

/// Parameters for [`issue_lease`].
pub struct IssueLeaseInput<'a> {
    pub id: &'a crate::identity::SecretId,
    pub machine: &'a str,
    pub unit: &'a str,
    pub requested_ttl_secs: Option<u64>,
    pub actor: &'a str,
    pub now_ms: u64,
}

/// Deterministic summary of a secret whose age meets or exceeds its rotation threshold.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DueRotationRecord {
    pub id: crate::identity::SecretId,
    pub current_version: u64,
    pub next_version: u64,
    pub updated_ms: u64,
    pub age_ms: u64,
    pub max_lease_secs: u64,
}

/// Derive a deterministic, collision-resistant ASCII slug identifier (`lease-<32-hex>`) for one
/// lease issuance.
#[must_use]
pub fn deterministic_lease_id(
    id: &crate::identity::SecretId,
    version: u64,
    machine: &str,
    unit: &str,
    issued_ms: u64,
    seq: u64,
) -> alloc::string::String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(LEASE_ID_DOMAIN);
    hasher.update(id.canonical_string().as_bytes());
    hasher.update(b"\0");
    hasher.update(&version.to_be_bytes());
    hasher.update(b"\0");
    hasher.update(machine.as_bytes());
    hasher.update(b"\0");
    hasher.update(unit.as_bytes());
    hasher.update(b"\0");
    hasher.update(&issued_ms.to_be_bytes());
    hasher.update(&seq.to_be_bytes());
    let digest = hasher.finalize();
    let hex = digest.to_hex();
    let prefix = hex.as_str().get(..32).unwrap_or(hex.as_str());
    alloc::format!("lease-{prefix}")
}

/// Issue a new deterministic, clock-injected ephemeral [`VaultLease`] on `catalog`.
///
/// Enforces machine revocation, secret existence, ACL machine/unit authorization, ACL
/// `max_lease_secs` ceiling, and bounded active lease capacity.
///
/// # Errors
/// Returns [`crate::identity::SecretError`] on validation, authorization, revocation, missing
/// secret, or capacity failure.
pub fn issue_lease(
    catalog: &mut crate::ledger::SecretCatalog,
    input: &IssueLeaseInput<'_>,
) -> core::result::Result<VaultLease, crate::identity::SecretError> {
    catalog.issue_lease(input)
}

/// Validate a presented `lease_id` against `catalog` at `now_ms`, verifying machine revocation,
/// lease revocation, clock-injected expiry (`now_ms < expires_ms`), and `(machine, unit,
/// secret_id)` scope binding.
///
/// # Errors
/// Returns [`crate::identity::SecretError`] if the machine is revoked, the lease is missing,
/// revoked, expired, or bound to a different machine/unit/secret.
pub fn validate_lease<'a>(
    catalog: &'a crate::ledger::SecretCatalog,
    lease_id: &str,
    machine: &str,
    unit: &str,
    secret_id: &crate::identity::SecretId,
    now_ms: u64,
) -> core::result::Result<&'a VaultLease, crate::identity::SecretError> {
    catalog.validate_lease(lease_id, machine, unit, secret_id, now_ms)
}

/// Revoke a single lease by `lease_id` immediately and record an audit event.
///
/// # Errors
/// Returns [`crate::identity::SecretError`] if `lease_id` is missing or inputs fail validation.
pub fn revoke_lease(
    catalog: &mut crate::ledger::SecretCatalog,
    lease_id: &str,
    actor: &str,
    reason: &str,
    now_ms: u64,
) -> core::result::Result<VaultLease, crate::identity::SecretError> {
    catalog.revoke_lease(lease_id, actor, reason, now_ms)
}

/// Deterministically garbage-collect all expired leases (`now_ms >= expires_ms`) from `catalog`,
/// returning the number of evicted lease records.
pub fn gc_expired_leases(catalog: &mut crate::ledger::SecretCatalog, now_ms: u64) -> u64 {
    catalog.gc_expired_leases(now_ms)
}

/// Deterministically list secrets due for monotonic rotation (`v -> v + 1`) at `now_ms`.
///
/// If `max_age_secs_override` is `Some(secs)`, a secret is due when `now_ms - updated_ms >= secs *
/// 1000`. Otherwise, each secret uses its own `acl.max_lease_secs * 1000` threshold.
#[must_use]
pub fn secrets_due_for_rotation(
    catalog: &crate::ledger::SecretCatalog,
    max_age_secs_override: Option<u64>,
    now_ms: u64,
) -> alloc::vec::Vec<DueRotationRecord> {
    catalog.secrets_due_for_rotation(max_age_secs_override, now_ms)
}

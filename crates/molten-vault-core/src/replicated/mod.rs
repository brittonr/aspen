//! Deterministic replicated state machine for `aspen-vault` over Raft with `2-of-4` threshold
//! custody, offline break-glass recovery receipts, and principal/grant revocation enforcement.
//!
//! Pure `#![no_std]` + `alloc`: zero filesystem I/O, zero networking, zero ambient clocks, and
//! zero plaintext retention inside replicated state or canonical snapshots.

mod apply;
mod authorize;
mod breakglass;
mod digest;
mod snapshot;
#[cfg(test)]
mod tests;
mod types;

pub use apply::RaftLogPosition;
pub use breakglass::*;
pub use types::*;

/// Canonical schema tag for serialized [`CatalogSnapshot`] records.
pub const VAULT_STATE_SNAPSHOT_SCHEMA: &str = "aspen.vault-state-machine-snapshot.v1";
/// Canonical schema tag for [`OfflineBreakGlassReceipt`] records.
pub const OFFLINE_BREAK_GLASS_SCHEMA: &str = "aspen.vault-offline-break-glass.v1";
/// Default threshold `k` for `2-of-4` custodian quorum policy.
pub const DEFAULT_CUSTODY_THRESHOLD: u8 = 2;
/// Default custodian count `n` for `2-of-4` custodian quorum policy.
pub const DEFAULT_CUSTODY_COUNT: usize = 4;
/// Maximum number of custodians permitted in a [`ThresholdCustodyPolicy`].
pub const MAX_CUSTODIANS: usize = 64;
/// Maximum number of retained [`OfflineBreakGlassReceipt`] records.
pub const MAX_BREAK_GLASS_RECEIPTS: usize = 256;
/// Maximum number of revoked principals or grants tracked in replicated state.
pub const MAX_REVOKED_PRINCIPALS: usize = 4_096;

/// Deterministic, Raft-replicated state machine for `aspen-vault`.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogStateMachine {
    last_applied_index: u64,
    last_applied_term: u64,
    kek_epoch: u64,
    kek_commitment_blake3: Option<alloc::string::String>,
    mandatory_kek_rotation_required: bool,
    custody_policy: ThresholdCustodyPolicy,
    custodian_shares: alloc::collections::BTreeMap<alloc::string::String, RegisteredCustodianShare>,
    revoked_principals: alloc::collections::BTreeMap<alloc::string::String, PrincipalRevocation>,
    revoked_grants: alloc::collections::BTreeMap<alloc::string::String, PrincipalRevocation>,
    break_glass_receipts: alloc::vec::Vec<OfflineBreakGlassReceipt>,
    catalog: crate::ledger::SecretCatalog,
}

impl Default for CatalogStateMachine {
    fn default() -> Self {
        Self::with_default_policy()
    }
}

impl CatalogStateMachine {
    /// Construct a fresh [`CatalogStateMachine`] with an explicit validated
    /// [`ThresholdCustodyPolicy`].
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] if `custody_policy` fails validation.
    pub fn new(custody_policy: ThresholdCustodyPolicy) -> core::result::Result<Self, crate::identity::SecretError> {
        custody_policy.validate()?;
        Ok(Self {
            last_applied_index: 0,
            last_applied_term: 0,
            kek_epoch: 1,
            kek_commitment_blake3: None,
            mandatory_kek_rotation_required: false,
            custody_policy,
            custodian_shares: alloc::collections::BTreeMap::new(),
            revoked_principals: alloc::collections::BTreeMap::new(),
            revoked_grants: alloc::collections::BTreeMap::new(),
            break_glass_receipts: alloc::vec::Vec::new(),
            catalog: crate::ledger::SecretCatalog::new(),
        })
    }

    /// Construct a fresh [`CatalogStateMachine`] with the default `2-of-4` threshold custody
    /// policy.
    #[must_use]
    pub fn with_default_policy() -> Self {
        Self {
            last_applied_index: 0,
            last_applied_term: 0,
            kek_epoch: 1,
            kek_commitment_blake3: None,
            mandatory_kek_rotation_required: false,
            custody_policy: ThresholdCustodyPolicy::default_two_of_four(),
            custodian_shares: alloc::collections::BTreeMap::new(),
            revoked_principals: alloc::collections::BTreeMap::new(),
            revoked_grants: alloc::collections::BTreeMap::new(),
            break_glass_receipts: alloc::vec::Vec::new(),
            catalog: crate::ledger::SecretCatalog::new(),
        }
    }

    /// Wrap an existing validated [`crate::ledger::SecretCatalog`] into a fresh state machine
    /// (for upgrading single-node stores to replicated Raft state).
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] if the catalog or policy is invalid.
    pub fn from_catalog(
        catalog: crate::ledger::SecretCatalog,
        custody_policy: ThresholdCustodyPolicy,
    ) -> core::result::Result<Self, crate::identity::SecretError> {
        catalog.validate()?;
        custody_policy.validate()?;
        Ok(Self {
            last_applied_index: 0,
            last_applied_term: 0,
            kek_epoch: 1,
            kek_commitment_blake3: None,
            mandatory_kek_rotation_required: false,
            custody_policy,
            custodian_shares: alloc::collections::BTreeMap::new(),
            revoked_principals: alloc::collections::BTreeMap::new(),
            revoked_grants: alloc::collections::BTreeMap::new(),
            break_glass_receipts: alloc::vec::Vec::new(),
            catalog,
        })
    }

    /// Last Raft log index deterministically applied to this state machine.
    #[must_use]
    pub const fn last_applied_index(&self) -> u64 {
        self.last_applied_index
    }

    /// Last Raft term deterministically applied to this state machine.
    #[must_use]
    pub const fn last_applied_term(&self) -> u64 {
        self.last_applied_term
    }

    /// Current monotonic KEK epoch.
    #[must_use]
    pub const fn kek_epoch(&self) -> u64 {
        self.kek_epoch
    }

    /// Active KEK BLAKE3 commitment hex, if committed.
    #[must_use]
    pub fn kek_commitment_blake3(&self) -> Option<&str> {
        self.kek_commitment_blake3.as_deref()
    }

    /// True if an offline break-glass recovery occurred and a fresh KEK rotation has not yet been
    /// committed.
    #[must_use]
    pub const fn mandatory_kek_rotation_required(&self) -> bool {
        self.mandatory_kek_rotation_required
    }

    /// Active threshold custody policy (`2-of-4` default).
    #[must_use]
    pub const fn custody_policy(&self) -> &ThresholdCustodyPolicy {
        &self.custody_policy
    }

    /// Registered custodian share commitments in deterministic custodian order.
    #[must_use]
    pub const fn custodian_shares(
        &self,
    ) -> &alloc::collections::BTreeMap<alloc::string::String, RegisteredCustodianShare> {
        &self.custodian_shares
    }

    /// Recorded offline break-glass receipts in chronological order.
    #[must_use]
    pub fn break_glass_receipts(&self) -> &[OfflineBreakGlassReceipt] {
        &self.break_glass_receipts
    }

    /// Borrow the underlying encrypted secret catalog.
    #[must_use]
    pub const fn catalog(&self) -> &crate::ledger::SecretCatalog {
        &self.catalog
    }

    /// Mutably borrow the underlying encrypted secret catalog (for local shell compatibility).
    pub const fn catalog_mut(&mut self) -> &mut crate::ledger::SecretCatalog {
        &mut self.catalog
    }

    /// True if `principal` is currently revoked.
    #[must_use]
    pub fn is_principal_revoked(&self, principal: &str) -> bool {
        self.revoked_principals.contains_key(principal) || self.catalog.is_machine_revoked(principal)
    }

    /// True if `grant_id` is currently revoked.
    #[must_use]
    pub fn is_grant_revoked(&self, grant_id: &str) -> bool {
        self.revoked_grants.contains_key(grant_id)
    }

    /// Total number of revoked principals.
    #[must_use]
    pub fn revoked_principal_count(&self) -> u64 {
        self.revoked_principals.len() as u64
    }

    /// Total number of revoked grants.
    #[must_use]
    pub fn revoked_grant_count(&self) -> u64 {
        self.revoked_grants.len() as u64
    }

    /// Compute a canonical, deterministic 64-character lowercase hex BLAKE3 digest over the entire
    /// replicated state machine. Two replicas applying the same Raft log produce identical digests.
    #[must_use]
    pub fn canonical_digest_hex(&self) -> alloc::string::String {
        digest::canonical_hex(self)
    }
}

fn validate_commitment_hex(
    hex: &str,
    label: crate::identity::FieldName<'_>,
) -> core::result::Result<(), crate::identity::SecretError> {
    let _decoded = crate::identity::encoding::decode_lower_hex_32(hex, label)?;
    Ok(())
}

fn validate_principal_label(value: &str) -> core::result::Result<(), crate::identity::SecretError> {
    if value.is_empty() || (value.len() as u64) > crate::identity::MAX_SLUG_BYTES {
        return Err(crate::identity::SecretError::validation(alloc::format!(
            "principal must be 1..={} ASCII bytes",
            crate::identity::MAX_SLUG_BYTES
        )));
    }
    if value.starts_with('.') || value.contains("..") {
        return Err(crate::identity::SecretError::validation("principal must not start with `.` or contain `..`"));
    }
    if !value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':' | b'@')) {
        return Err(crate::identity::SecretError::validation("principal contains forbidden characters"));
    }
    Ok(())
}

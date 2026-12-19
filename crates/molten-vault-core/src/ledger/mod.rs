//! Deterministic pure state machine for the Aspen Native Vault Authority catalog.
//!
//! Stores ONLY [`crate::policy::EnvelopeCiphertext`], ACLs, machine revocations, and a bounded
//! audit ring buffer (`MAX_AUDIT_EVENTS`). Plaintext never enters [`SecretCatalog`].

mod fetch;
mod mutations;

/// Authorized secret fetch result returned by [`SecretCatalog::authorize_fetch`] and
/// [`SecretCatalog::authorize_fetch_with_capability`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub struct AuthorizedFetch {
    pub id: crate::identity::SecretId,
    pub envelope: crate::policy::EnvelopeCiphertext,
    pub lease_secs: u64,
    pub allow_offline_cache: bool,
    pub encrypted_ref: crate::attest::VaultEncryptedRef,
    pub reveal_receipt: crate::attest::VaultRevealReceipt,
    pub capability: Option<crate::tokens::VerifiedCapabilityClaims>,
}

/// Parameters for [`SecretCatalog::put_or_rotate`].
pub struct PutSecretInput<'a> {
    pub id: crate::identity::SecretId,
    pub envelope: crate::policy::EnvelopeCiphertext,
    pub acl: crate::policy::SecretAcl,
    pub actor: &'a str,
    pub now_ms: u64,
}

/// Parameters for [`SecretCatalog::authorize_fetch_with_capability`].
pub struct FetchAuthorizationInput<'a> {
    pub id: &'a crate::identity::SecretId,
    pub machine: &'a str,
    pub unit: &'a str,
    pub capability_token: Option<&'a str>,
    pub capability_key: Option<&'a crate::tokens::CapabilityAuthorityKey>,
    pub now_ms: u64,
}

const CATALOG_ROOT_DOMAIN: &[u8] = b"aspen.vault.catalog-root.v1\0";

const fn default_next_lease_seq() -> u64 {
    1
}

/// Pure, replicated Vault Authority catalog state.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecretCatalog {
    pub(super) entries: alloc::collections::BTreeMap<alloc::string::String, crate::policy::SecretRecord>,
    pub(super) revoked_machines: alloc::collections::BTreeMap<alloc::string::String, crate::policy::MachineRevocation>,
    pub(super) audit: alloc::collections::VecDeque<crate::journal::SecretAuditEvent>,
    pub(super) next_audit_seq: u64,
    pub(super) rv: u64,
    #[serde(default)]
    pub(super) leases: alloc::collections::BTreeMap<alloc::string::String, crate::lease::VaultLease>,
    #[serde(default = "default_next_lease_seq")]
    pub(super) next_lease_seq: u64,
    #[serde(default)]
    pub(super) reveal_receipts: alloc::collections::VecDeque<crate::attest::VaultRevealReceipt>,
}

impl Default for SecretCatalog {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretCatalog {
    /// Create an empty secret catalog.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: alloc::collections::BTreeMap::new(),
            revoked_machines: alloc::collections::BTreeMap::new(),
            audit: alloc::collections::VecDeque::new(),
            next_audit_seq: 1,
            rv: 0,
            leases: alloc::collections::BTreeMap::new(),
            next_lease_seq: 1,
            reveal_receipts: alloc::collections::VecDeque::new(),
        }
    }

    /// Monotonic revision counter bumped on every committed mutation.
    #[must_use]
    pub const fn rv(&self) -> u64 {
        self.rv
    }

    /// Total number of secrets currently stored.
    #[must_use]
    pub fn secret_count(&self) -> u64 {
        self.entries.len() as u64
    }

    /// True if `id` already exists in the catalog.
    #[must_use]
    pub fn contains_secret(&self, id: &crate::identity::SecretId) -> bool {
        self.entries.contains_key(&id.canonical_string())
    }

    /// Expected next monotonic version for `id` (`1` if new, `prev + 1` if rotating).
    #[must_use]
    pub fn next_version(&self, id: &crate::identity::SecretId) -> u64 {
        let key = id.canonical_string();
        self.entries.get(&key).map_or(1, |record| record.envelope.version.saturating_add(1))
    }

    /// Current ACL for `id`, if present (useful for rotation preserving existing ACL).
    #[must_use]
    pub fn current_acl(&self, id: &crate::identity::SecretId) -> Option<&crate::policy::SecretAcl> {
        let key = id.canonical_string();
        self.entries.get(&key).map(|record| &record.acl)
    }

    /// True if `machine` is currently revoked.
    #[must_use]
    pub fn is_machine_revoked(&self, machine: &str) -> bool {
        self.revoked_machines.contains_key(machine)
    }

    /// List all currently revoked machines in deterministic order.
    #[must_use]
    pub fn revoked_machines(&self) -> alloc::vec::Vec<crate::policy::MachineRevocation> {
        self.revoked_machines.values().cloned().collect()
    }

    /// Return metadata + version + ACL + BLAKE3 commitments for all stored secrets. Never returns
    /// ciphertexts or plaintext.
    #[must_use]
    pub fn list_metadata(&self) -> alloc::vec::Vec<crate::policy::SecretMetadata> {
        self.entries
            .values()
            .map(|record| crate::policy::SecretMetadata {
                id: record.id.clone(),
                version: record.envelope.version,
                algorithm: record.envelope.algorithm.clone(),
                aad_blake3: record.envelope.aad_blake3.clone(),
                ciphertext_blake3: record.envelope.ciphertext_blake3.clone(),
                acl: record.acl.clone(),
                created_ms: record.created_ms,
                updated_by: record.updated_by.clone(),
                updated_ms: record.updated_ms,
            })
            .collect()
    }

    /// Return the most recent `limit` audit events in chronological order (capped at
    /// [`crate::policy::MAX_AUDIT_EVENTS`]).
    #[must_use]
    pub fn audit_log(&self, limit: u64) -> alloc::vec::Vec<crate::journal::SecretAuditEvent> {
        let cap_u64 = limit.min(crate::policy::MAX_AUDIT_EVENTS);
        let Ok(cap) = usize::try_from(cap_u64) else {
            return alloc::vec::Vec::new();
        };
        if cap == 0 {
            return alloc::vec::Vec::new();
        }
        let skip = self.audit.len().saturating_sub(cap);
        self.audit.iter().skip(skip).cloned().collect()
    }

    /// Total number of events currently retained in the bounded audit ring buffer.
    #[must_use]
    pub fn audit_len(&self) -> u64 {
        self.audit.len() as u64
    }

    /// Borrow a stored secret record by `id` (envelope ciphertext + metadata only; never
    /// plaintext).
    #[must_use]
    pub fn get_record(&self, id: &crate::identity::SecretId) -> Option<&crate::policy::SecretRecord> {
        let key = id.canonical_string();
        self.entries.get(&key)
    }

    /// Look up one lease by `lease_id`.
    #[must_use]
    pub fn get_lease(&self, lease_id: &str) -> Option<&crate::lease::VaultLease> {
        self.leases.get(lease_id)
    }

    /// List all tracked leases in deterministic order.
    #[must_use]
    pub fn list_leases(&self) -> alloc::vec::Vec<crate::lease::VaultLease> {
        self.leases.values().cloned().collect()
    }

    /// Count all non-revoked, non-expired leases at `now_ms`.
    #[must_use]
    pub fn active_lease_count(&self, now_ms: u64) -> u64 {
        self.leases.values().filter(|lease| lease.is_active_at(now_ms)).count() as u64
    }

    /// Return all active leases for `machine` at `now_ms`.
    #[must_use]
    pub fn active_leases_for_machine(&self, machine: &str, now_ms: u64) -> alloc::vec::Vec<crate::lease::VaultLease> {
        self.leases
            .values()
            .filter(|lease| lease.machine == machine && lease.is_active_at(now_ms))
            .cloned()
            .collect()
    }

    /// Deterministically list secrets due for rotation (`v -> v + 1`) at `now_ms`.
    #[must_use]
    pub fn secrets_due_for_rotation(
        &self,
        max_age_secs_override: Option<u64>,
        now_ms: u64,
    ) -> alloc::vec::Vec<crate::lease::DueRotationRecord> {
        let mut due = alloc::vec::Vec::new();
        for record in self.entries.values() {
            let threshold_secs = max_age_secs_override.unwrap_or(record.acl.max_lease_secs);
            let threshold_ms = threshold_secs.saturating_mul(1_000);
            let age_ms = now_ms.saturating_sub(record.updated_ms);
            if age_ms >= threshold_ms {
                due.push(crate::lease::DueRotationRecord {
                    id: record.id.clone(),
                    current_version: record.envelope.version,
                    next_version: record.envelope.version.saturating_add(1),
                    updated_ms: record.updated_ms,
                    age_ms,
                    max_lease_secs: record.acl.max_lease_secs,
                });
            }
        }
        due
    }

    /// Return the most recent `limit` recorded reveal receipts in chronological order (capped at
    /// [`crate::attest::MAX_REVEAL_RECEIPTS`]).
    #[must_use]
    pub fn reveal_receipts(&self, limit: u64) -> alloc::vec::Vec<crate::attest::VaultRevealReceipt> {
        let cap_u64 = limit.min(crate::attest::MAX_REVEAL_RECEIPTS);
        let Ok(cap) = usize::try_from(cap_u64) else {
            return alloc::vec::Vec::new();
        };
        if cap == 0 {
            return alloc::vec::Vec::new();
        }
        let skip = self.reveal_receipts.len().saturating_sub(cap);
        self.reveal_receipts.iter().skip(skip).cloned().collect()
    }

    /// Append a [`crate::attest::VaultRevealReceipt`] into the bounded receipt ring buffer.
    pub fn record_reveal_receipt(&mut self, receipt: crate::attest::VaultRevealReceipt) {
        while (self.reveal_receipts.len() as u64) >= crate::attest::MAX_REVEAL_RECEIPTS {
            let _evicted = self.reveal_receipts.pop_front();
        }
        self.reveal_receipts.push_back(receipt);
    }

    /// Compute the canonical 64-character lowercase hex BLAKE3 root digest of the replicated
    /// encrypted catalog state (`rv`, sorted encrypted secret records, sorted machine revocations,
    /// sorted leases).
    ///
    /// Local read-only audit/receipt logs are intentionally excluded so replicas that apply the
    /// same replicated log produce byte-identical catalog root digests regardless of local read
    /// traffic. Zero plaintext ever enters this computation.
    #[must_use]
    pub fn catalog_root_blake3(&self) -> alloc::string::String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(CATALOG_ROOT_DOMAIN);
        hasher.update(&self.rv.to_be_bytes());
        hasher.update(&(self.entries.len() as u64).to_be_bytes());
        for (key, rec) in &self.entries {
            hash_str(&mut hasher, key);
            hasher.update(&rec.envelope.version.to_be_bytes());
            hash_str(&mut hasher, &rec.envelope.algorithm);
            hash_str(&mut hasher, &rec.envelope.aad_blake3);
            hash_str(&mut hasher, &rec.envelope.ciphertext_blake3);
            hasher.update(&rec.envelope.created_ms.to_be_bytes());
            hasher.update(&(rec.acl.allowed_machines.len() as u64).to_be_bytes());
            for m in &rec.acl.allowed_machines {
                hash_str(&mut hasher, m);
            }
            hasher.update(&(rec.acl.allowed_units.len() as u64).to_be_bytes());
            for u in &rec.acl.allowed_units {
                hash_str(&mut hasher, u);
            }
            hasher.update(&rec.acl.max_lease_secs.to_be_bytes());
            hasher.update(&[u8::from(rec.acl.allow_offline_cache)]);
            hasher.update(&rec.created_ms.to_be_bytes());
            hash_str(&mut hasher, &rec.updated_by);
            hasher.update(&rec.updated_ms.to_be_bytes());
        }
        hasher.update(&(self.revoked_machines.len() as u64).to_be_bytes());
        for (machine, rev) in &self.revoked_machines {
            hash_str(&mut hasher, machine);
            hash_str(&mut hasher, &rev.actor);
            hash_str(&mut hasher, &rev.reason);
            hasher.update(&rev.revoked_ms.to_be_bytes());
        }
        hasher.update(&(self.leases.len() as u64).to_be_bytes());
        for (lease_id, lease) in &self.leases {
            hash_str(&mut hasher, lease_id);
            hash_str(&mut hasher, &lease.secret_id.canonical_string());
            hasher.update(&lease.secret_version.to_be_bytes());
            hash_str(&mut hasher, &lease.machine);
            hash_str(&mut hasher, &lease.unit);
            hasher.update(&lease.issued_ms.to_be_bytes());
            hasher.update(&lease.expires_ms.to_be_bytes());
            hasher.update(&lease.ttl_secs.to_be_bytes());
            hasher.update(&[u8::from(lease.revoked)]);
            hasher.update(&lease.revoked_ms.unwrap_or(0).to_be_bytes());
            hash_str(&mut hasher, lease.revoke_reason.as_deref().unwrap_or(""));
        }
        alloc::string::String::from(hasher.finalize().to_hex().as_str())
    }

    /// Canonical `blake3:<64-hex>` content reference for [`Self::catalog_root_blake3`].
    #[must_use]
    pub fn catalog_root_ref(&self) -> alloc::string::String {
        alloc::format!("blake3:{}", self.catalog_root_blake3())
    }

    /// Validate an entire deserialized catalog (e.g. loaded from disk or Raft snapshot).
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] if any record or bound is invalid.
    pub fn validate(&self) -> core::result::Result<(), crate::identity::SecretError> {
        if (self.entries.len() as u64) > crate::policy::MAX_SECRETS {
            return Err(crate::identity::SecretError::CapacityExceeded(alloc::format!(
                "catalog exceeds {} secrets",
                crate::policy::MAX_SECRETS
            )));
        }
        if (self.audit.len() as u64) > crate::policy::MAX_AUDIT_EVENTS {
            return Err(crate::identity::SecretError::Validation(alloc::format!(
                "catalog audit log exceeds {} events",
                crate::policy::MAX_AUDIT_EVENTS
            )));
        }
        if (self.leases.len() as u64) > crate::lease::MAX_ACTIVE_LEASES {
            return Err(crate::identity::SecretError::CapacityExceeded(alloc::format!(
                "catalog exceeds {} active leases",
                crate::lease::MAX_ACTIVE_LEASES
            )));
        }
        if (self.reveal_receipts.len() as u64) > crate::attest::MAX_REVEAL_RECEIPTS {
            return Err(crate::identity::SecretError::Validation(alloc::format!(
                "catalog reveal receipts exceed {} records",
                crate::attest::MAX_REVEAL_RECEIPTS
            )));
        }
        for (key, record) in &self.entries {
            record.id.validate()?;
            if record.id.canonical_string() != *key {
                return Err(crate::identity::SecretError::validation(alloc::format!(
                    "secret catalog key `{key}` does not match canonical id `{}`",
                    record.id.canonical_string()
                )));
            }
            record.acl.validate(&record.id.scope)?;
            record.envelope.validate(&record.id)?;
            crate::identity::validate_actor(&record.updated_by)?;
        }
        for (machine, rev) in &self.revoked_machines {
            crate::identity::validate_slug("revoked_machine", machine)?;
            if rev.machine != *machine {
                return Err(crate::identity::SecretError::validation(
                    "revoked_machines key does not match record machine",
                ));
            }
            crate::identity::validate_actor(&rev.actor)?;
            crate::identity::validate_reason(&rev.reason)?;
        }
        for (lease_id, lease) in &self.leases {
            lease.validate()?;
            if lease.lease_id != *lease_id {
                return Err(crate::identity::SecretError::validation("leases key does not match record lease_id"));
            }
        }
        Ok(())
    }

    pub(super) fn push_audit(&mut self, mut event: crate::journal::SecretAuditEvent) {
        if self.next_audit_seq == 0 {
            self.next_audit_seq = 1;
        }
        event.seq = self.next_audit_seq;
        self.next_audit_seq = self.next_audit_seq.saturating_add(1);
        while (self.audit.len() as u64) >= crate::policy::MAX_AUDIT_EVENTS {
            let _evicted = self.audit.pop_front();
        }
        self.audit.push_back(event);
    }
}

fn hash_str(hasher: &mut blake3::Hasher, value: &str) {
    hasher.update(&(value.len() as u64).to_be_bytes());
    hasher.update(value.as_bytes());
}

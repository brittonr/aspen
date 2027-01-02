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
    pub encrypted_ref: crate::attest::SealedSecretRef,
    pub reveal_receipt: crate::attest::RevealReceipt,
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

/// Machine and workload unit requesting a secret fetch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FetchRequester<'a> {
    pub machine: &'a str,
    pub unit: &'a str,
}

/// Audit parameters for recording an external fetch or UKI attestation denial.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FetchDenialInput<'a> {
    pub id: Option<crate::identity::SecretId>,
    pub machine: &'a str,
    pub unit: Option<&'a str>,
    pub reason: &'a str,
    pub now_ms: u64,
}

/// Parameters for [`SecretCatalog::revoke_machine`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RevokeMachineInput<'a> {
    pub machine: &'a str,
    pub actor: &'a str,
    pub reason: &'a str,
    pub now_ms: u64,
}

/// Parameters for [`SecretCatalog::restore_machine`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RestoreMachineInput<'a> {
    pub machine: &'a str,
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

    /// Return the most recent `max_events` audit events in chronological order (capped at
    /// [`crate::policy::MAX_AUDIT_EVENTS`]).
    #[must_use]
    pub fn audit_log(&self, max_events: u64) -> alloc::vec::Vec<crate::journal::SecretAuditEvent> {
        let cap_u64 = max_events.min(crate::policy::MAX_AUDIT_EVENTS);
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
            crate::identity::validate_slug(crate::identity::FieldName("revoked_machine"), machine)?;
            if rev.machine != *machine {
                return Err(crate::identity::SecretError::validation(
                    "revoked_machines key does not match record machine",
                ));
            }
            crate::identity::validate_actor(&rev.actor)?;
            crate::identity::validate_reason(&rev.reason)?;
        }
        debug_assert!((self.entries.len() as u64) <= crate::policy::MAX_SECRETS);
        debug_assert!((self.audit.len() as u64) <= crate::policy::MAX_AUDIT_EVENTS);
        Ok(())
    }

    pub(crate) fn push_audit(&mut self, mut event: crate::journal::SecretAuditEvent) {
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

    pub(crate) fn bump_rv(&mut self) {
        self.rv = self.rv.saturating_add(1);
    }

    pub(crate) const fn entries_map(
        &self,
    ) -> &alloc::collections::BTreeMap<alloc::string::String, crate::policy::SecretRecord> {
        &self.entries
    }

    pub(crate) const fn revoked_machines_map(
        &self,
    ) -> &alloc::collections::BTreeMap<alloc::string::String, crate::policy::MachineRevocation> {
        &self.revoked_machines
    }

    pub(crate) const fn audit_queue(&self) -> &alloc::collections::VecDeque<crate::journal::SecretAuditEvent> {
        &self.audit
    }

    pub(crate) const fn next_audit_seq(&self) -> u64 {
        self.next_audit_seq
    }
}

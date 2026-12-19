//! Pure `#![no_std]` 5-node replicated Vault catalog state machine.
//!
//! Guarantees:
//! - Strictly monotonic `(term, index)` fencing on every replicated entry and snapshot install.
//! - Deterministic BLAKE3 catalog root digest committed on every entry and verified on replay,
//!   delta catch-up, and snapshot installation.
//! - Zero plaintext ever enters [`VaultReplicationCommand`], [`VaultLogEntry`], [`VaultSnapshot`],
//!   [`VaultPeerDelta`], or any `Debug` output (envelope-encrypted ciphertexts only).

/// Schema identifier for persisted [`VaultReplicationState`] files.
pub const VAULT_REPLICATION_LOG_SCHEMA: &str = "aspen.vault-replication-log.v1";
/// Schema identifier for verified [`VaultSnapshot`] payloads.
pub const VAULT_SNAPSHOT_SCHEMA: &str = "aspen.vault-snapshot.v1";
/// Schema identifier for [`VaultPeerDelta`] catch-up sync payloads.
pub const VAULT_PEER_DELTA_SCHEMA: &str = "aspen.vault-peer-delta.v1";
/// Default maximum number of retained replicated log entries before automatic snapshot compaction.
pub const DEFAULT_MAX_RETAINED_LOG_ENTRIES: u64 = 4_096;
/// Maximum number of log entries shipped in a single [`VaultPeerDelta::Entries`] response.
pub const MAX_PEER_DELTA_ENTRIES: u64 = 1_024;

const LOG_ENTRY_DIGEST_DOMAIN: &[u8] = b"aspen.vault.replication-entry.v1\0";

/// Majority quorum size for a cluster of `cluster_size` voting vault nodes (`floor(n / 2) + 1`).
///
/// For a 5-node fleet (`aspen1`, `aspen2`, `aspen3`, `britton-desktop`, `britton-mac-pro`),
/// `quorum_size(5) == 3`, surviving up to 2 simultaneous node outages.
#[must_use]
pub const fn quorum_size(cluster_size: usize) -> usize {
    (cluster_size / 2).saturating_add(1)
}

/// Deterministic replicated catalog mutation command.
///
/// Carries ONLY envelope-encrypted [`crate::policy::EnvelopeCiphertext`] payloads, ACLs, machine
/// revocations, and lease metadata — NEVER secret plaintext or KEK material.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum VaultReplicationCommand {
    PutSecret {
        id: crate::identity::SecretId,
        envelope: crate::policy::EnvelopeCiphertext,
        acl: crate::policy::SecretAcl,
        actor: alloc::string::String,
        now_ms: u64,
    },
    RotateSecret {
        id: crate::identity::SecretId,
        envelope: crate::policy::EnvelopeCiphertext,
        #[serde(default)]
        #[serde(skip_serializing_if = "Option::is_none")]
        acl: Option<crate::policy::SecretAcl>,
        actor: alloc::string::String,
        now_ms: u64,
    },
    RevokeMachine {
        machine: alloc::string::String,
        actor: alloc::string::String,
        reason: alloc::string::String,
        now_ms: u64,
    },
    RestoreMachine {
        machine: alloc::string::String,
        actor: alloc::string::String,
        now_ms: u64,
    },
    IssueLease {
        lease: crate::lease::VaultLease,
        actor: alloc::string::String,
    },
    RevokeLease {
        lease_id: alloc::string::String,
        actor: alloc::string::String,
        reason: alloc::string::String,
        now_ms: u64,
    },
    GcExpiredLeases {
        actor: alloc::string::String,
        now_ms: u64,
    },
}

impl VaultReplicationCommand {
    /// Validate command invariants independently of catalog state.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] if any identifier, envelope commitment, ACL, or
    /// lease field is malformed.
    pub fn validate(&self) -> core::result::Result<(), crate::identity::SecretError> {
        match self {
            Self::PutSecret {
                id,
                envelope,
                acl,
                actor,
                ..
            } => {
                id.validate()?;
                envelope.validate(id)?;
                acl.validate(&id.scope)?;
                crate::identity::validate_actor(actor)?;
                if envelope.version != 1 {
                    return Err(crate::identity::SecretError::VersionMismatch {
                        expected: 1,
                        provided: envelope.version,
                    });
                }
                Ok(())
            }
            Self::RotateSecret {
                id,
                envelope,
                acl,
                actor,
                ..
            } => {
                id.validate()?;
                envelope.validate(id)?;
                if let Some(updated_acl) = acl {
                    updated_acl.validate(&id.scope)?;
                }
                crate::identity::validate_actor(actor)?;
                if envelope.version < 2 {
                    return Err(crate::identity::SecretError::VersionMismatch {
                        expected: 2,
                        provided: envelope.version,
                    });
                }
                Ok(())
            }
            Self::RevokeMachine {
                machine, actor, reason, ..
            } => {
                crate::identity::validate_slug("machine", machine)?;
                crate::identity::validate_actor(actor)?;
                crate::identity::validate_reason(reason)
            }
            Self::RestoreMachine { machine, actor, .. } => {
                crate::identity::validate_slug("machine", machine)?;
                crate::identity::validate_actor(actor)
            }
            Self::IssueLease { lease, actor } => {
                lease.validate()?;
                crate::identity::validate_actor(actor)
            }
            Self::RevokeLease {
                lease_id,
                actor,
                reason,
                ..
            } => {
                crate::identity::validate_slug("lease_id", lease_id)?;
                crate::identity::validate_actor(actor)?;
                crate::identity::validate_reason(reason)
            }
            Self::GcExpiredLeases { actor, .. } => crate::identity::validate_actor(actor),
        }
    }

    fn hash_into(&self, hasher: &mut blake3::Hasher) {
        match self {
            Self::PutSecret {
                id,
                envelope,
                acl,
                actor,
                now_ms,
            } => {
                hash_str(hasher, "put_secret");
                hash_str(hasher, &id.canonical_string());
                hash_envelope_meta(hasher, envelope);
                hash_acl(hasher, acl);
                hash_str(hasher, actor);
                hasher.update(&now_ms.to_be_bytes());
            }
            Self::RotateSecret {
                id,
                envelope,
                acl,
                actor,
                now_ms,
            } => {
                hash_str(hasher, "rotate_secret");
                hash_str(hasher, &id.canonical_string());
                hash_envelope_meta(hasher, envelope);
                match acl {
                    Some(a) => {
                        hasher.update(&[1_u8]);
                        hash_acl(hasher, a);
                    }
                    None => {
                        hasher.update(&[0_u8]);
                    }
                }
                hash_str(hasher, actor);
                hasher.update(&now_ms.to_be_bytes());
            }
            Self::RevokeMachine {
                machine,
                actor,
                reason,
                now_ms,
            } => {
                hash_str(hasher, "revoke_machine");
                hash_str(hasher, machine);
                hash_str(hasher, actor);
                hash_str(hasher, reason);
                hasher.update(&now_ms.to_be_bytes());
            }
            Self::RestoreMachine { machine, actor, now_ms } => {
                hash_str(hasher, "restore_machine");
                hash_str(hasher, machine);
                hash_str(hasher, actor);
                hasher.update(&now_ms.to_be_bytes());
            }
            Self::IssueLease { lease, actor } => {
                hash_str(hasher, "issue_lease");
                hash_str(hasher, &lease.lease_id);
                hash_str(hasher, &lease.secret_id.canonical_string());
                hasher.update(&lease.secret_version.to_be_bytes());
                hash_str(hasher, &lease.machine);
                hash_str(hasher, &lease.unit);
                hasher.update(&lease.issued_ms.to_be_bytes());
                hasher.update(&lease.expires_ms.to_be_bytes());
                hasher.update(&lease.ttl_secs.to_be_bytes());
                hash_str(hasher, actor);
            }
            Self::RevokeLease {
                lease_id,
                actor,
                reason,
                now_ms,
            } => {
                hash_str(hasher, "revoke_lease");
                hash_str(hasher, lease_id);
                hash_str(hasher, actor);
                hash_str(hasher, reason);
                hasher.update(&now_ms.to_be_bytes());
            }
            Self::GcExpiredLeases { actor, now_ms } => {
                hash_str(hasher, "gc_expired_leases");
                hash_str(hasher, actor);
                hasher.update(&now_ms.to_be_bytes());
            }
        }
    }
}

/// One replicated Vault catalog log entry with strictly monotonic `(term, index)` fencing and
/// chained BLAKE3 catalog root commitments.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VaultLogEntry {
    pub term: u64,
    pub index: u64,
    pub prev_catalog_root: alloc::string::String,
    pub catalog_root: alloc::string::String,
    pub entry_blake3: alloc::string::String,
    pub command: VaultReplicationCommand,
}

impl VaultLogEntry {
    /// Compute the deterministic 64-hex BLAKE3 digest for this log entry's fencing coordinates,
    /// chained catalog roots, and encrypted command payload.
    #[must_use]
    pub fn compute_digest(
        term: u64,
        index: u64,
        prev_catalog_root: &str,
        catalog_root: &str,
        command: &VaultReplicationCommand,
    ) -> alloc::string::String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(LOG_ENTRY_DIGEST_DOMAIN);
        hasher.update(&term.to_be_bytes());
        hasher.update(&index.to_be_bytes());
        hash_str(&mut hasher, prev_catalog_root);
        hash_str(&mut hasher, catalog_root);
        command.hash_into(&mut hasher);
        alloc::string::String::from(hasher.finalize().to_hex().as_str())
    }

    /// Validate structural invariants, command commitments, and `entry_blake3` integrity.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on any tampering or validation violation.
    pub fn validate(&self) -> core::result::Result<(), crate::identity::SecretError> {
        if self.term == 0 {
            return Err(crate::identity::SecretError::validation("replication entry term must be >= 1"));
        }
        if self.index == 0 {
            return Err(crate::identity::SecretError::validation("replication entry index must be >= 1"));
        }
        let _prev = crate::identity::encoding::decode_lower_hex_32(&self.prev_catalog_root, "prev_catalog_root")?;
        let _root = crate::identity::encoding::decode_lower_hex_32(&self.catalog_root, "catalog_root")?;
        let _entry = crate::identity::encoding::decode_lower_hex_32(&self.entry_blake3, "entry_blake3")?;
        self.command.validate()?;
        let expected =
            Self::compute_digest(self.term, self.index, &self.prev_catalog_root, &self.catalog_root, &self.command);
        if !crate::identity::encoding::ct_eq_str(&self.entry_blake3, &expected) {
            return Err(crate::identity::SecretError::crypto("replication log entry BLAKE3 digest mismatch"));
        }
        Ok(())
    }
}

/// Verified full encrypted catalog snapshot at `(last_included_term, last_included_index)`.
///
/// Contains ZERO plaintext — only envelope-encrypted ciphertexts, ACLs, revocations, and leases.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VaultSnapshot {
    pub schema: alloc::string::String,
    pub last_included_term: u64,
    pub last_included_index: u64,
    pub catalog_root_blake3: alloc::string::String,
    pub catalog: crate::ledger::SecretCatalog,
}

impl VaultSnapshot {
    /// Validate schema tag, catalog invariants, and BLAKE3 catalog root commitment.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] if the snapshot is malformed or tampered with.
    pub fn validate(&self) -> core::result::Result<(), crate::identity::SecretError> {
        if self.schema != VAULT_SNAPSHOT_SCHEMA {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "unsupported vault snapshot schema `{}` (expected `{VAULT_SNAPSHOT_SCHEMA}`)",
                self.schema
            )));
        }
        if self.last_included_index > 0 && self.last_included_term == 0 {
            return Err(crate::identity::SecretError::validation(
                "non-empty vault snapshot must have last_included_term >= 1",
            ));
        }
        self.catalog.validate()?;
        let computed = self.catalog.catalog_root_blake3();
        if !crate::identity::encoding::ct_eq_str(&self.catalog_root_blake3, &computed) {
            return Err(crate::identity::SecretError::crypto("vault snapshot catalog_root_blake3 mismatch"));
        }
        Ok(())
    }
}

/// Catch-up delta payload exchanged over `/v1/vault/sync` and Iroh ALPN `/onix/vault/1`.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum VaultPeerDelta {
    /// Requester is already at (or ahead of) this peer's `last_applied_index`.
    UpToDate {
        schema: alloc::string::String,
        current_term: u64,
        last_applied_index: u64,
        catalog_root_blake3: alloc::string::String,
    },
    /// Incremental replicated entries from `base_index + 1` through `last_applied_index`.
    Entries {
        schema: alloc::string::String,
        current_term: u64,
        base_index: u64,
        base_catalog_root: alloc::string::String,
        last_applied_index: u64,
        catalog_root_blake3: alloc::string::String,
        entries: alloc::vec::Vec<VaultLogEntry>,
    },
    /// Full verified encrypted snapshot (plus any trailing entries) for peers behind compaction.
    Snapshot {
        schema: alloc::string::String,
        current_term: u64,
        snapshot: VaultSnapshot,
        #[serde(default)]
        trailing_entries: alloc::vec::Vec<VaultLogEntry>,
    },
}

/// Deterministic replicated Vault catalog state machine.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VaultReplicationState {
    pub schema: alloc::string::String,
    pub node_id: alloc::string::String,
    pub current_term: u64,
    pub last_applied_term: u64,
    pub last_applied_index: u64,
    pub snapshot_term: u64,
    pub snapshot_index: u64,
    pub snapshot_catalog_root: alloc::string::String,
    pub catalog_root_blake3: alloc::string::String,
    pub max_retained_entries: u64,
    pub catalog: crate::ledger::SecretCatalog,
    pub log: alloc::collections::VecDeque<VaultLogEntry>,
}

impl VaultReplicationState {
    /// Create a fresh empty replicated Vault state machine for `node_id`.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] if `node_id` is not a valid ASCII slug.
    pub fn new(node_id: impl Into<alloc::string::String>) -> core::result::Result<Self, crate::identity::SecretError> {
        let node = node_id.into();
        crate::identity::validate_slug("replication.node_id", &node)?;
        let catalog = crate::ledger::SecretCatalog::new();
        let root = catalog.catalog_root_blake3();
        Ok(Self {
            schema: alloc::string::String::from(VAULT_REPLICATION_LOG_SCHEMA),
            node_id: node,
            current_term: 1,
            last_applied_term: 0,
            last_applied_index: 0,
            snapshot_term: 0,
            snapshot_index: 0,
            snapshot_catalog_root: root.clone(),
            catalog_root_blake3: root,
            max_retained_entries: DEFAULT_MAX_RETAINED_LOG_ENTRIES,
            catalog,
            log: alloc::collections::VecDeque::new(),
        })
    }

    /// Bootstrap a replicated state machine from an existing validated
    /// [`crate::ledger::SecretCatalog`] (e.g., upgrading an existing single-node store).
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] if `node_id` or `catalog` fails validation.
    pub fn from_existing_catalog(
        node_id: impl Into<alloc::string::String>,
        catalog: crate::ledger::SecretCatalog,
    ) -> core::result::Result<Self, crate::identity::SecretError> {
        let node = node_id.into();
        crate::identity::validate_slug("replication.node_id", &node)?;
        catalog.validate()?;
        let root = catalog.catalog_root_blake3();
        let base_index = catalog.rv();
        let base_term = u64::from(base_index > 0);
        Ok(Self {
            schema: alloc::string::String::from(VAULT_REPLICATION_LOG_SCHEMA),
            node_id: node,
            current_term: base_term.max(1),
            last_applied_term: base_term,
            last_applied_index: base_index,
            snapshot_term: base_term,
            snapshot_index: base_index,
            snapshot_catalog_root: root.clone(),
            catalog_root_blake3: root,
            max_retained_entries: DEFAULT_MAX_RETAINED_LOG_ENTRIES,
            catalog,
            log: alloc::collections::VecDeque::new(),
        })
    }

    /// Advance the local Raft fencing term monotonically (`new_term >= self.current_term`).
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] if `new_term < self.current_term` or
    /// `new_term == 0`.
    pub fn advance_term(&mut self, new_term: u64) -> core::result::Result<u64, crate::identity::SecretError> {
        if new_term == 0 || new_term < self.current_term {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "term regression rejected: current_term={}, proposed={new_term}",
                self.current_term
            )));
        }
        self.current_term = new_term;
        Ok(self.current_term)
    }

    /// Propose and deterministically apply `command` at fencing `term`, appending a newly sealed
    /// [`VaultLogEntry`] to the replicated log.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] if `term` regresses or `command` fails catalog
    /// validation/authorization/version checks.
    pub fn propose_and_apply(
        &mut self,
        term: u64,
        command: VaultReplicationCommand,
    ) -> core::result::Result<VaultLogEntry, crate::identity::SecretError> {
        if term == 0 || term < self.current_term || term < self.last_applied_term {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "stale fencing term {term} (current_term={}, last_applied_term={})",
                self.current_term,
                self.last_applied_term
            )));
        }
        command.validate()?;

        let mut candidate = self.catalog.clone();
        apply_command_to_catalog(&mut candidate, &command)?;
        let new_root = candidate.catalog_root_blake3();
        let next_index = self.last_applied_index.saturating_add(1);
        let entry_blake3 =
            VaultLogEntry::compute_digest(term, next_index, &self.catalog_root_blake3, &new_root, &command);
        let entry = VaultLogEntry {
            term,
            index: next_index,
            prev_catalog_root: self.catalog_root_blake3.clone(),
            catalog_root: new_root.clone(),
            entry_blake3,
            command,
        };

        self.catalog = candidate;
        self.current_term = term;
        self.last_applied_term = term;
        self.last_applied_index = next_index;
        self.catalog_root_blake3 = new_root;
        self.log.push_back(entry.clone());
        self.enforce_log_retention();
        Ok(entry)
    }

    /// Deterministically verify and apply one replicated [`VaultLogEntry`] on a follower/replica.
    ///
    /// Enforces strictly monotonic `(term, index)` fencing, `prev_catalog_root` chain continuity,
    /// entry BLAKE3 digest verification, and post-apply `catalog_root` match.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on any fencing, gap, digest, or state mismatch.
    pub fn apply_entry(&mut self, entry: &VaultLogEntry) -> core::result::Result<(), crate::identity::SecretError> {
        entry.validate()?;

        if entry.term < self.last_applied_term || entry.term < self.current_term {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "fencing violation: entry term {} < local term ({}, applied={})",
                entry.term,
                self.current_term,
                self.last_applied_term
            )));
        }
        let expected_index = self.last_applied_index.saturating_add(1);
        if entry.index != expected_index {
            return Err(crate::identity::SecretError::VersionMismatch {
                expected: expected_index,
                provided: entry.index,
            });
        }
        if !crate::identity::encoding::ct_eq_str(&entry.prev_catalog_root, &self.catalog_root_blake3) {
            return Err(crate::identity::SecretError::crypto(alloc::format!(
                "catalog root chain break at index {}: expected prev_root `{}`, got `{}`",
                entry.index,
                self.catalog_root_blake3,
                entry.prev_catalog_root
            )));
        }

        let mut candidate = self.catalog.clone();
        apply_command_to_catalog(&mut candidate, &entry.command)?;
        let computed_root = candidate.catalog_root_blake3();
        if !crate::identity::encoding::ct_eq_str(&computed_root, &entry.catalog_root) {
            return Err(crate::identity::SecretError::crypto(alloc::format!(
                "post-apply catalog root mismatch at index {}",
                entry.index
            )));
        }

        self.catalog = candidate;
        self.current_term = entry.term;
        self.last_applied_term = entry.term;
        self.last_applied_index = entry.index;
        self.catalog_root_blake3 = computed_root;
        self.log.push_back(entry.clone());
        self.enforce_log_retention();
        Ok(())
    }

    /// Build a verified [`VaultSnapshot`] of the current encrypted catalog state.
    #[must_use]
    pub fn snapshot(&self) -> VaultSnapshot {
        VaultSnapshot {
            schema: alloc::string::String::from(VAULT_SNAPSHOT_SCHEMA),
            last_included_term: self.last_applied_term,
            last_included_index: self.last_applied_index,
            catalog_root_blake3: self.catalog_root_blake3.clone(),
            catalog: self.catalog.clone(),
        }
    }

    /// Atomically install a verified [`VaultSnapshot`], rejecting regressed `(term, index)` or
    /// tampered catalog root digests.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] if the snapshot is invalid, stale, or divergent.
    pub fn install_snapshot(
        &mut self,
        snapshot: &VaultSnapshot,
    ) -> core::result::Result<(), crate::identity::SecretError> {
        snapshot.validate()?;
        if snapshot.last_included_term < self.last_applied_term
            || (snapshot.last_included_term == self.last_applied_term
                && snapshot.last_included_index < self.last_applied_index)
        {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "snapshot regression rejected: snapshot ({}, {}) < local ({}, {})",
                snapshot.last_included_term,
                snapshot.last_included_index,
                self.last_applied_term,
                self.last_applied_index
            )));
        }
        if snapshot.last_included_index == self.last_applied_index
            && snapshot.last_included_term == self.last_applied_term
        {
            if !crate::identity::encoding::ct_eq_str(&snapshot.catalog_root_blake3, &self.catalog_root_blake3) {
                return Err(crate::identity::SecretError::crypto(
                    "snapshot catalog_root_blake3 diverges from local state at identical (term, index)",
                ));
            }
            return Ok(());
        }

        self.catalog = snapshot.catalog.clone();
        self.current_term = self.current_term.max(snapshot.last_included_term);
        self.last_applied_term = snapshot.last_included_term;
        self.last_applied_index = snapshot.last_included_index;
        self.snapshot_term = snapshot.last_included_term;
        self.snapshot_index = snapshot.last_included_index;
        self.snapshot_catalog_root = snapshot.catalog_root_blake3.clone();
        self.catalog_root_blake3 = snapshot.catalog_root_blake3.clone();
        self.log.clear();
        Ok(())
    }

    /// Compact retained log entries up to and including `compact_index`, advancing the snapshot
    /// watermark so older peers catch up via [`VaultPeerDelta::Snapshot`].
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] if `compact_index >
    /// self.last_applied_index`.
    pub fn compact_through(&mut self, compact_index: u64) -> core::result::Result<u64, crate::identity::SecretError> {
        if compact_index > self.last_applied_index {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "cannot compact through index {compact_index} beyond last_applied_index {}",
                self.last_applied_index
            )));
        }
        let mut evicted = 0_u64;
        while let Some(front) = self.log.front() {
            if front.index <= compact_index {
                let Some(entry) = self.log.pop_front() else {
                    break;
                };
                self.snapshot_index = entry.index;
                self.snapshot_term = entry.term;
                self.snapshot_catalog_root = entry.catalog_root;
                evicted = evicted.saturating_add(1);
            } else {
                break;
            }
        }
        Ok(evicted)
    }

    /// Construct a [`VaultPeerDelta`] bringing a peer at `peer_last_applied_index` up to date via
    /// incremental entries when available or a full verified snapshot when behind compaction.
    #[must_use]
    pub fn build_peer_delta(&self, peer_last_applied_index: u64, peer_catalog_root: Option<&str>) -> VaultPeerDelta {
        if peer_last_applied_index >= self.last_applied_index {
            return VaultPeerDelta::UpToDate {
                schema: alloc::string::String::from(VAULT_PEER_DELTA_SCHEMA),
                current_term: self.current_term,
                last_applied_index: self.last_applied_index,
                catalog_root_blake3: self.catalog_root_blake3.clone(),
            };
        }

        // Can serve incremental entries if peer is at or ahead of our snapshot boundary and
        // the gap is within MAX_PEER_DELTA_ENTRIES.
        let gap = self.last_applied_index.saturating_sub(peer_last_applied_index);
        let can_stream_entries = peer_last_applied_index >= self.snapshot_index
            && gap <= MAX_PEER_DELTA_ENTRIES
            && self.log.front().is_some_and(|first| first.index <= peer_last_applied_index.saturating_add(1));

        if can_stream_entries {
            let entries: alloc::vec::Vec<VaultLogEntry> =
                self.log.iter().filter(|e| e.index > peer_last_applied_index).cloned().collect();
            if let Some(first_delta) = entries.first()
                && first_delta.index == peer_last_applied_index.saturating_add(1)
            {
                let root_matches = peer_catalog_root.is_none_or(|peer_root| {
                    crate::identity::encoding::ct_eq_str(peer_root, &first_delta.prev_catalog_root)
                });
                if root_matches {
                    return VaultPeerDelta::Entries {
                        schema: alloc::string::String::from(VAULT_PEER_DELTA_SCHEMA),
                        current_term: self.current_term,
                        base_index: peer_last_applied_index,
                        base_catalog_root: first_delta.prev_catalog_root.clone(),
                        last_applied_index: self.last_applied_index,
                        catalog_root_blake3: self.catalog_root_blake3.clone(),
                        entries,
                    };
                }
            }
        }

        VaultPeerDelta::Snapshot {
            schema: alloc::string::String::from(VAULT_PEER_DELTA_SCHEMA),
            current_term: self.current_term,
            snapshot: self.snapshot(),
            trailing_entries: alloc::vec::Vec::new(),
        }
    }

    /// Atomically apply a received [`VaultPeerDelta`] to bring this node up to date.
    ///
    /// Returns the number of replicated log entries applied (or `1` when a newer snapshot was
    /// installed, `0` when already up to date).
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on schema mismatch, fencing violation, root digest
    /// divergence, or tampered entries/snapshot. State is unchanged on error.
    pub fn apply_peer_delta(
        &mut self,
        delta: &VaultPeerDelta,
    ) -> core::result::Result<u64, crate::identity::SecretError> {
        let mut candidate = self.clone();
        let applied = match delta {
            VaultPeerDelta::UpToDate {
                schema,
                current_term,
                last_applied_index,
                catalog_root_blake3,
            } => {
                validate_delta_schema(schema)?;
                if *last_applied_index == candidate.last_applied_index
                    && !crate::identity::encoding::ct_eq_str(catalog_root_blake3, &candidate.catalog_root_blake3)
                {
                    return Err(crate::identity::SecretError::crypto(
                        "peer reports same last_applied_index with divergent catalog_root_blake3",
                    ));
                }
                if *current_term > candidate.current_term {
                    candidate.current_term = *current_term;
                }
                0
            }
            VaultPeerDelta::Entries {
                schema,
                current_term,
                base_index,
                base_catalog_root,
                last_applied_index,
                catalog_root_blake3,
                entries,
            } => {
                validate_delta_schema(schema)?;
                if *base_index != candidate.last_applied_index {
                    return Err(crate::identity::SecretError::VersionMismatch {
                        expected: candidate.last_applied_index,
                        provided: *base_index,
                    });
                }
                if !crate::identity::encoding::ct_eq_str(base_catalog_root, &candidate.catalog_root_blake3) {
                    return Err(crate::identity::SecretError::crypto("peer delta base_catalog_root mismatch"));
                }
                if (entries.len() as u64) > MAX_PEER_DELTA_ENTRIES {
                    return Err(crate::identity::SecretError::CapacityExceeded(alloc::format!(
                        "peer delta exceeds {MAX_PEER_DELTA_ENTRIES} entries"
                    )));
                }
                for entry in entries {
                    candidate.apply_entry(entry)?;
                }
                if candidate.last_applied_index != *last_applied_index {
                    return Err(crate::identity::SecretError::VersionMismatch {
                        expected: *last_applied_index,
                        provided: candidate.last_applied_index,
                    });
                }
                if !crate::identity::encoding::ct_eq_str(&candidate.catalog_root_blake3, catalog_root_blake3) {
                    return Err(crate::identity::SecretError::crypto("peer delta final catalog_root_blake3 mismatch"));
                }
                if *current_term > candidate.current_term {
                    candidate.current_term = *current_term;
                }
                entries.len() as u64
            }
            VaultPeerDelta::Snapshot {
                schema,
                current_term,
                snapshot,
                trailing_entries,
            } => {
                validate_delta_schema(schema)?;
                let prev_index = candidate.last_applied_index;
                candidate.install_snapshot(snapshot)?;
                let mut count = u64::from(candidate.last_applied_index > prev_index);
                for entry in trailing_entries {
                    candidate.apply_entry(entry)?;
                    count = count.saturating_add(1);
                }
                if *current_term > candidate.current_term {
                    candidate.current_term = *current_term;
                }
                count
            }
        };
        *self = candidate;
        Ok(applied)
    }

    /// Validate persisted replication state invariants, catalog integrity, and log chain
    /// continuity.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on any schema, digest, or log continuity failure.
    pub fn validate(&self) -> core::result::Result<(), crate::identity::SecretError> {
        if self.schema != VAULT_REPLICATION_LOG_SCHEMA {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "unsupported replication log schema `{}` (expected `{VAULT_REPLICATION_LOG_SCHEMA}`)",
                self.schema
            )));
        }
        crate::identity::validate_slug("replication.node_id", &self.node_id)?;
        self.catalog.validate()?;
        let computed = self.catalog.catalog_root_blake3();
        if !crate::identity::encoding::ct_eq_str(&self.catalog_root_blake3, &computed) {
            return Err(crate::identity::SecretError::crypto(
                "replication state catalog_root_blake3 does not match catalog contents",
            ));
        }
        let mut expected_index = self.snapshot_index;
        let mut expected_term = self.snapshot_term;
        let mut expected_root = self.snapshot_catalog_root.as_str();
        for entry in &self.log {
            entry.validate()?;
            expected_index = expected_index.saturating_add(1);
            if entry.index != expected_index {
                return Err(crate::identity::SecretError::VersionMismatch {
                    expected: expected_index,
                    provided: entry.index,
                });
            }
            if entry.term < expected_term {
                return Err(crate::identity::SecretError::validation("replication log term is non-monotonic"));
            }
            if !crate::identity::encoding::ct_eq_str(&entry.prev_catalog_root, expected_root) {
                return Err(crate::identity::SecretError::crypto("replication log prev_catalog_root chain is broken"));
            }
            expected_term = entry.term;
            expected_root = entry.catalog_root.as_str();
        }
        if expected_index != self.last_applied_index {
            return Err(crate::identity::SecretError::VersionMismatch {
                expected: self.last_applied_index,
                provided: expected_index,
            });
        }
        if !crate::identity::encoding::ct_eq_str(expected_root, &self.catalog_root_blake3) {
            return Err(crate::identity::SecretError::crypto(
                "replication log tail root does not match state catalog_root_blake3",
            ));
        }
        Ok(())
    }

    fn enforce_log_retention(&mut self) {
        let cap = self.max_retained_entries.max(1);
        while (self.log.len() as u64) > cap {
            if let Some(evicted) = self.log.pop_front() {
                self.snapshot_index = evicted.index;
                self.snapshot_term = evicted.term;
                self.snapshot_catalog_root = evicted.catalog_root;
            }
        }
    }
}

fn validate_delta_schema(schema: &str) -> core::result::Result<(), crate::identity::SecretError> {
    if schema != VAULT_PEER_DELTA_SCHEMA {
        return Err(crate::identity::SecretError::validation(alloc::format!(
            "unsupported vault peer delta schema `{schema}` (expected `{VAULT_PEER_DELTA_SCHEMA}`)"
        )));
    }
    Ok(())
}

fn apply_command_to_catalog(
    catalog: &mut crate::ledger::SecretCatalog,
    command: &VaultReplicationCommand,
) -> core::result::Result<(), crate::identity::SecretError> {
    match command {
        VaultReplicationCommand::PutSecret {
            id,
            envelope,
            acl,
            actor,
            now_ms,
        } => {
            if catalog.contains_secret(id) {
                let expected = catalog.next_version(id);
                return Err(crate::identity::SecretError::VersionMismatch {
                    expected,
                    provided: envelope.version,
                });
            }
            let _notif = catalog.put_or_rotate(crate::ledger::PutSecretInput {
                id: id.clone(),
                envelope: envelope.clone(),
                acl: acl.clone(),
                actor: actor.as_str(),
                now_ms: *now_ms,
            })?;
            Ok(())
        }
        VaultReplicationCommand::RotateSecret {
            id,
            envelope,
            acl,
            actor,
            now_ms,
        } => {
            let effective_acl = match acl {
                Some(explicit) => explicit.clone(),
                None => catalog.current_acl(id).cloned().ok_or_else(|| {
                    crate::identity::SecretError::NotFound(alloc::format!(
                        "cannot rotate non-existent secret `{}`",
                        id.canonical_string()
                    ))
                })?,
            };
            let _notif = catalog.put_or_rotate(crate::ledger::PutSecretInput {
                id: id.clone(),
                envelope: envelope.clone(),
                acl: effective_acl,
                actor: actor.as_str(),
                now_ms: *now_ms,
            })?;
            Ok(())
        }
        VaultReplicationCommand::RevokeMachine {
            machine,
            actor,
            reason,
            now_ms,
        } => {
            let _rec = catalog.revoke_machine(machine, actor, reason, *now_ms)?;
            Ok(())
        }
        VaultReplicationCommand::RestoreMachine { machine, actor, now_ms } => {
            let _was = catalog.restore_machine(machine, actor, *now_ms)?;
            Ok(())
        }
        VaultReplicationCommand::IssueLease { lease, actor } => {
            let _lease = catalog.apply_replicated_lease(lease.clone(), actor)?;
            Ok(())
        }
        VaultReplicationCommand::RevokeLease {
            lease_id,
            actor,
            reason,
            now_ms,
        } => {
            let _revoked = catalog.revoke_lease(lease_id, actor, reason, *now_ms)?;
            Ok(())
        }
        VaultReplicationCommand::GcExpiredLeases { actor, now_ms } => {
            crate::identity::validate_actor(actor)?;
            let _removed = catalog.gc_expired_leases(*now_ms);
            Ok(())
        }
    }
}

fn hash_str(hasher: &mut blake3::Hasher, value: &str) {
    hasher.update(&(value.len() as u64).to_be_bytes());
    hasher.update(value.as_bytes());
}

fn hash_envelope_meta(hasher: &mut blake3::Hasher, envelope: &crate::policy::EnvelopeCiphertext) {
    hasher.update(&envelope.version.to_be_bytes());
    hash_str(hasher, &envelope.algorithm);
    hash_str(hasher, &envelope.aad_blake3);
    hash_str(hasher, &envelope.ciphertext_blake3);
    hasher.update(&envelope.created_ms.to_be_bytes());
}

fn hash_acl(hasher: &mut blake3::Hasher, acl: &crate::policy::SecretAcl) {
    hasher.update(&(acl.allowed_machines.len() as u64).to_be_bytes());
    for m in &acl.allowed_machines {
        hash_str(hasher, m);
    }
    hasher.update(&(acl.allowed_units.len() as u64).to_be_bytes());
    for u in &acl.allowed_units {
        hash_str(hasher, u);
    }
    hasher.update(&acl.max_lease_secs.to_be_bytes());
    hasher.update(&[u8::from(acl.allow_offline_cache)]);
}

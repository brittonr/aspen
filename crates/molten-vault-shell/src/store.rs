//! Durable, thread-safe replicated Vault Authority store backed by `molten-vault-core`.

/// Health snapshot reported by `GET /v1/secrets/health`.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct VaultHealthSummary {
    pub secret_count: u64,
    pub revoked_machine_count: u64,
    pub audit_count: u64,
    pub rv: u64,
    pub catalog_root_blake3: String,
    pub current_term: u64,
    pub last_applied_index: u64,
    pub active_lease_count: u64,
}

/// Replicated catalog status snapshot reported by loopback `GET /v1/vault/status` and
/// authenticated Iroh `/onix/vault/1`.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VaultReplicationStatus {
    pub node_id: String,
    pub current_term: u64,
    pub last_applied_term: u64,
    pub last_applied_index: u64,
    pub snapshot_term: u64,
    pub snapshot_index: u64,
    pub catalog_root_blake3: String,
    pub log_len: u64,
    pub rv: u64,
}

#[derive(Debug)]
struct StoreState {
    replication: molten_vault_core::VaultReplicationState,
    stage_seq: u64,
}

/// Thread-safe, durable Aspen Vault Authority replicated catalog + in-memory Cluster KEK.
pub struct VaultStore {
    file_path: std::path::PathBuf,
    repl_path: std::path::PathBuf,
    kek: molten_vault_core::ClusterKek,
    capability_key: molten_vault_core::CapabilityAuthorityKey,
    receipt_signing_key: molten_vault_core::RevealReceiptSigningKey,
    replication_auth_key: molten_vault_core::VaultReplicationAuthKey,
    node_signing_key: Option<::iroh::SecretKey>,
    state: std::sync::Mutex<StoreState>,
}

impl core::fmt::Debug for VaultStore {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("VaultStore")
            .field("file_path", &self.file_path)
            .field("repl_path", &self.repl_path)
            .field("kek", &self.kek)
            .field("capability_key", &self.capability_key)
            .field("receipt_signing_key", &self.receipt_signing_key)
            .field("replication_auth_key", &self.replication_auth_key)
            .field("has_node_signing_key", &self.node_signing_key.is_some())
            .finish()
    }
}

impl VaultStore {
    /// Open or initialize a durable vault store in `state_dir`, loading the Cluster KEK strictly
    /// into memory from `kek_file`.
    ///
    /// # Errors
    /// Returns a diagnostic if the KEK file or existing catalog fails validation.
    pub fn open(state_dir: &std::path::Path, kek_file: &std::path::Path) -> core::result::Result<Self, String> {
        let kek = crate::persist::load_kek_file(kek_file)?;
        Self::open_with_kek(state_dir, kek)
    }

    /// Open or initialize a durable vault store in `state_dir`, reconstructing the Cluster KEK
    /// strictly in memory from a `k`-of-`n` quorum of Shamir share files.
    ///
    /// # Errors
    /// Returns a diagnostic if share loading, quorum/commitment verification, or existing catalog
    /// validation fails.
    pub fn open_with_kek_shares(
        state_dir: &std::path::Path,
        share_paths: &[std::path::PathBuf],
    ) -> core::result::Result<Self, String> {
        let kek = crate::persist::load_kek_from_shares(share_paths)?;
        Self::open_with_kek(state_dir, kek)
    }

    /// Open or initialize a durable vault store in `state_dir` with an explicit in-memory KEK.
    ///
    /// # Errors
    /// Returns a diagnostic if `state_dir` cannot be created or if an existing catalog fails
    /// validation.
    pub fn open_with_kek(
        state_dir: &std::path::Path,
        kek: molten_vault_core::ClusterKek,
    ) -> core::result::Result<Self, String> {
        Self::open_with_kek_and_node_id(state_dir, kek, "local-vault")
    }

    /// Open or initialize a durable replicated vault store in `state_dir` with an explicit
    /// in-memory KEK and logical replica `node_id`.
    ///
    /// # Errors
    /// Returns a diagnostic if `state_dir` cannot be created, `node_id` is invalid, or persisted
    /// state fails validation.
    pub fn open_with_kek_and_node_id(
        state_dir: &std::path::Path,
        kek: molten_vault_core::ClusterKek,
        node_id: &str,
    ) -> core::result::Result<Self, String> {
        std::fs::create_dir_all(state_dir)
            .map_err(|err| format!("cannot create vault state dir {}: {err}", state_dir.display()))?;
        let file_path = state_dir.join(crate::persist::VAULT_CATALOG_FILENAME);
        let repl_path = state_dir.join(crate::persist::VAULT_REPLICATION_FILENAME);
        let replication = crate::persist::load_replication_state_if_present(state_dir, node_id)?;
        let capability_key = molten_vault_core::CapabilityAuthorityKey::derive_from_kek(&kek);
        let receipt_signing_key = molten_vault_core::RevealReceiptSigningKey::derive_from_kek(&kek);
        let replication_auth_key = molten_vault_core::VaultReplicationAuthKey::derive_from_kek(&kek);
        Ok(Self {
            file_path,
            repl_path,
            kek,
            capability_key,
            receipt_signing_key,
            replication_auth_key,
            node_signing_key: None,
            state: std::sync::Mutex::new(StoreState {
                replication,
                stage_seq: 0,
            }),
        })
    }

    /// Attach this replica's Ed25519 node signing key so every proposed
    /// [`molten_vault_core::VaultLogEntry`] and generated [`molten_vault_core::VaultSnapshot`]
    /// carries a verifiable Ed25519 signature (`verify_strict`).
    #[must_use]
    pub fn with_node_signing_key(mut self, secret_key: ::iroh::SecretKey) -> Self {
        self.node_signing_key = Some(secret_key);
        self
    }

    /// Borrow the active in-memory Cluster KEK.
    #[must_use]
    pub const fn kek(&self) -> &molten_vault_core::ClusterKek {
        &self.kek
    }

    /// Borrow the derived capability-token authority key.
    #[must_use]
    pub const fn capability_key(&self) -> &molten_vault_core::CapabilityAuthorityKey {
        &self.capability_key
    }

    /// Borrow the derived reveal-receipt signing key.
    #[must_use]
    pub const fn receipt_signing_key(&self) -> &molten_vault_core::RevealReceiptSigningKey {
        &self.receipt_signing_key
    }

    /// Borrow the derived cluster replication authentication key.
    #[must_use]
    pub const fn replication_auth_key(&self) -> &molten_vault_core::VaultReplicationAuthKey {
        &self.replication_auth_key
    }

    /// Path to the encrypted catalog file on disk.
    #[must_use]
    pub fn catalog_path(&self) -> &std::path::Path {
        &self.file_path
    }

    /// Path to the replicated state/log file on disk.
    #[must_use]
    pub fn replication_path(&self) -> &std::path::Path {
        &self.repl_path
    }

    /// True if `id` already exists in the catalog.
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn contains_secret(&self, id: &molten_vault_core::SecretId) -> core::result::Result<bool, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        Ok(guard.replication.catalog.contains_secret(id))
    }

    /// Next monotonic version expected for `id`.
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn next_version(&self, id: &molten_vault_core::SecretId) -> core::result::Result<u64, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        Ok(guard.replication.catalog.next_version(id))
    }

    /// Current ACL for `id`, if it exists.
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn current_acl(
        &self,
        id: &molten_vault_core::SecretId,
    ) -> core::result::Result<Option<molten_vault_core::SecretAcl>, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        Ok(guard.replication.catalog.current_acl(id).cloned())
    }

    /// True if `machine` is currently revoked.
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn is_machine_revoked(&self, machine: &str) -> core::result::Result<bool, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        Ok(guard.replication.catalog.is_machine_revoked(machine))
    }

    /// Seal `plaintext` into an [`molten_vault_core::EnvelopeCiphertext`] using fresh CSPRNG
    /// entropy.
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] on invalid input or encryption failure.
    pub fn seal_for_put(
        &self,
        id: &molten_vault_core::SecretId,
        version: u64,
        plaintext: &[u8],
        now_ms: u64,
    ) -> core::result::Result<molten_vault_core::EnvelopeCiphertext, molten_vault_core::SecretError> {
        let entropy = crate::persist::generate_envelope_entropy()?;
        molten_vault_core::seal_secret(molten_vault_core::SealRequest {
            kek: &self.kek,
            id,
            version,
            plaintext,
            now_ms,
            entropy,
        })
    }

    /// Commit a sealed envelope and ACL to the replicated catalog and persist atomically.
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] on validation, version, or persistence error.
    pub fn put_or_rotate(
        &self,
        input: molten_vault_core::PutSecretInput<'_>,
    ) -> core::result::Result<molten_vault_core::RotationNotification, molten_vault_core::SecretError> {
        let (notif, _entry) = self.put_or_rotate_with_entry(input)?;
        Ok(notif)
    }

    /// Commit a sealed envelope and ACL to the replicated catalog, returning both the rotation
    /// notification and the authenticated [`molten_vault_core::VaultLogEntry`] for peer
    /// replication.
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] on validation, version, or persistence error.
    pub fn put_or_rotate_with_entry(
        &self,
        input: molten_vault_core::PutSecretInput<'_>,
    ) -> core::result::Result<
        (molten_vault_core::RotationNotification, molten_vault_core::VaultLogEntry),
        molten_vault_core::SecretError,
    > {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| molten_vault_core::SecretError::validation("vault store lock poisoned"))?;
        let mut candidate = guard.replication.clone();
        let term = candidate.current_term.max(1);
        let is_existing = candidate.catalog.contains_secret(&input.id);
        let affected_machines = match &input.id.scope {
            molten_vault_core::SecretScope::Machine(machine) => {
                let mut set = std::collections::BTreeSet::new();
                set.insert(machine.clone());
                set
            }
            molten_vault_core::SecretScope::Shared => input.acl.allowed_machines.clone(),
        };
        let notification = molten_vault_core::RotationNotification {
            id: input.id.clone(),
            version: input.envelope.version,
            ciphertext_blake3: input.envelope.ciphertext_blake3.clone(),
            affected_machines,
            affected_units: input.acl.allowed_units.clone(),
            updated_by: input.actor.to_owned(),
            updated_ms: input.now_ms,
        };
        let command = if is_existing {
            molten_vault_core::VaultReplicationCommand::RotateSecret {
                id: input.id,
                envelope: input.envelope,
                acl: Some(input.acl),
                actor: input.actor.to_owned(),
                now_ms: input.now_ms,
            }
        } else {
            molten_vault_core::VaultReplicationCommand::PutSecret {
                id: input.id,
                envelope: input.envelope,
                acl: input.acl,
                actor: input.actor.to_owned(),
                now_ms: input.now_ms,
            }
        };
        let entry = self.propose_signed(&mut candidate, term, command)?;
        self.commit_candidate_locked(&mut guard, candidate)?;
        Ok((notification, entry))
    }

    /// Authorize `(machine, unit)` (plus optional capability token) for `id`, record a signed
    /// reveal receipt & audit event, and open the envelope on success.
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] if unauthorized, revoked, missing, or decryption
    /// fails.
    pub fn authorize_and_open(
        &self,
        id: &molten_vault_core::SecretId,
        machine: &str,
        unit: &str,
        capability_token: Option<&str>,
        now_ms: u64,
    ) -> core::result::Result<
        (molten_vault_core::AuthorizedFetch, molten_vault_core::SecretPlaintext),
        molten_vault_core::SecretError,
    > {
        self.authorize_and_open_with_lease(id, machine, unit, capability_token, None, now_ms)
    }

    /// Authorize `(machine, unit)` with optional capability token AND optional ephemeral
    /// `lease_id`, sign and persist the [`molten_vault_core::VaultRevealReceipt`], and open the
    /// envelope on success.
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] if unauthorized, lease invalid/expired, revoked,
    /// missing, or decryption fails.
    pub fn authorize_and_open_with_lease(
        &self,
        id: &molten_vault_core::SecretId,
        machine: &str,
        unit: &str,
        capability_token: Option<&str>,
        lease_id: Option<&str>,
        now_ms: u64,
    ) -> core::result::Result<
        (molten_vault_core::AuthorizedFetch, molten_vault_core::SecretPlaintext),
        molten_vault_core::SecretError,
    > {
        let auth_result = {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| molten_vault_core::SecretError::validation("vault store lock poisoned"))?;
            let result = guard.replication.catalog.authorize_fetch_with_lease_and_signer(
                &molten_vault_core::FetchAuthorizationInput {
                    id,
                    machine,
                    unit,
                    capability_token,
                    capability_key: Some(&self.capability_key),
                    now_ms,
                },
                lease_id,
                Some(&self.receipt_signing_key),
            );
            let next_seq = guard.stage_seq.saturating_add(1);
            if crate::persist::persist_replication_atomic(
                &self.repl_path,
                &self.file_path,
                &guard.replication,
                next_seq,
            )
            .is_ok()
            {
                guard.stage_seq = next_seq;
            }
            result
        };
        let authorized = auth_result?;
        let plaintext = molten_vault_core::open_secret(&self.kek, &authorized.id, &authorized.envelope)?;
        Ok((authorized, plaintext))
    }

    /// Record an external fetch denial (such as machine spoofing or unknown peer) in the audit log.
    pub fn record_external_fetch_denial(
        &self,
        id: Option<molten_vault_core::SecretId>,
        machine: &str,
        unit: Option<&str>,
        reason: &str,
        now_ms: u64,
    ) {
        if let Ok(mut guard) = self.state.lock() {
            guard.replication.catalog.record_external_fetch_denial(id, machine, unit, reason, now_ms);
            let next_seq = guard.stage_seq.saturating_add(1);
            if crate::persist::persist_replication_atomic(
                &self.repl_path,
                &self.file_path,
                &guard.replication,
                next_seq,
            )
            .is_ok()
            {
                guard.stage_seq = next_seq;
            }
        }
    }

    /// Record an explicit measured-UKI attestation denial (`UkiAttestationDenied`) in the audit
    /// log and persist atomically.
    pub fn record_uki_attestation_denial(
        &self,
        id: Option<molten_vault_core::SecretId>,
        machine: &str,
        unit: Option<&str>,
        reason: &str,
        now_ms: u64,
    ) {
        if let Ok(mut guard) = self.state.lock() {
            guard.replication.catalog.record_uki_attestation_denial(id, machine, unit, reason, now_ms);
            let next_seq = guard.stage_seq.saturating_add(1);
            if crate::persist::persist_replication_atomic(
                &self.repl_path,
                &self.file_path,
                &guard.replication,
                next_seq,
            )
            .is_ok()
            {
                guard.stage_seq = next_seq;
            }
        }
    }

    /// Record a signed [`molten_vault_core::VaultRevealReceipt`] and audit event for a peer Shamir
    /// KEK unseal share decision.
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn record_unseal_share_decision(
        &self,
        requester_machine: &str,
        allowed: bool,
        reason: Option<&str>,
        now_ms: u64,
    ) -> core::result::Result<molten_vault_core::VaultRevealReceipt, String> {
        let mut guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        let receipt = guard.replication.catalog.record_unseal_share_decision(
            requester_machine,
            allowed,
            reason,
            now_ms,
            Some(&self.receipt_signing_key),
        );
        let next_seq = guard.stage_seq.saturating_add(1);
        if crate::persist::persist_replication_atomic(&self.repl_path, &self.file_path, &guard.replication, next_seq)
            .is_ok()
        {
            guard.stage_seq = next_seq;
        }
        Ok(receipt)
    }

    /// Revoke a machine immediately (also invalidating all active leases for that machine) and
    /// persist atomically.
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] on invalid inputs or persistence failure.
    pub fn revoke_machine(
        &self,
        machine: &str,
        actor: &str,
        reason: &str,
        now_ms: u64,
    ) -> core::result::Result<molten_vault_core::MachineRevocation, molten_vault_core::SecretError> {
        let (record, _entry) = self.revoke_machine_with_entry(machine, actor, reason, now_ms)?;
        Ok(record)
    }

    /// Revoke a machine immediately, returning both the revocation record and its replicated
    /// [`molten_vault_core::VaultLogEntry`].
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] on invalid inputs or persistence failure.
    pub fn revoke_machine_with_entry(
        &self,
        machine: &str,
        actor: &str,
        reason: &str,
        now_ms: u64,
    ) -> core::result::Result<
        (molten_vault_core::MachineRevocation, molten_vault_core::VaultLogEntry),
        molten_vault_core::SecretError,
    > {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| molten_vault_core::SecretError::validation("vault store lock poisoned"))?;
        let mut candidate = guard.replication.clone();
        let term = candidate.current_term.max(1);
        let entry =
            self.propose_signed(&mut candidate, term, molten_vault_core::VaultReplicationCommand::RevokeMachine {
                machine: machine.to_owned(),
                actor: actor.to_owned(),
                reason: reason.to_owned(),
                now_ms,
            })?;
        let record = molten_vault_core::MachineRevocation {
            machine: machine.to_owned(),
            actor: actor.to_owned(),
            reason: reason.to_owned(),
            revoked_ms: now_ms,
        };
        self.commit_candidate_locked(&mut guard, candidate)?;
        Ok((record, entry))
    }

    /// Restore a previously revoked machine and persist atomically.
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] on invalid inputs or persistence failure.
    pub fn restore_machine(
        &self,
        machine: &str,
        actor: &str,
        now_ms: u64,
    ) -> core::result::Result<bool, molten_vault_core::SecretError> {
        let (was_revoked, _entry) = self.restore_machine_with_entry(machine, actor, now_ms)?;
        Ok(was_revoked)
    }

    /// Restore a previously revoked machine, returning `(was_revoked, entry)`.
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] on invalid inputs or persistence failure.
    pub fn restore_machine_with_entry(
        &self,
        machine: &str,
        actor: &str,
        now_ms: u64,
    ) -> core::result::Result<(bool, molten_vault_core::VaultLogEntry), molten_vault_core::SecretError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| molten_vault_core::SecretError::validation("vault store lock poisoned"))?;
        let was_revoked = guard.replication.catalog.is_machine_revoked(machine);
        let mut candidate = guard.replication.clone();
        let term = candidate.current_term.max(1);
        let entry =
            self.propose_signed(&mut candidate, term, molten_vault_core::VaultReplicationCommand::RestoreMachine {
                machine: machine.to_owned(),
                actor: actor.to_owned(),
                now_ms,
            })?;
        self.commit_candidate_locked(&mut guard, candidate)?;
        Ok((was_revoked, entry))
    }

    /// Issue a deterministic ephemeral lease and commit it to the replicated log.
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] on ACL, revocation, TTL, or persistence failure.
    pub fn issue_lease(
        &self,
        input: &molten_vault_core::IssueLeaseInput<'_>,
    ) -> core::result::Result<
        (molten_vault_core::VaultLease, molten_vault_core::VaultLogEntry),
        molten_vault_core::SecretError,
    > {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| molten_vault_core::SecretError::validation("vault store lock poisoned"))?;
        let mut probe_catalog = guard.replication.catalog.clone();
        let lease = molten_vault_core::issue_lease(&mut probe_catalog, input)?;
        let mut candidate = guard.replication.clone();
        let term = candidate.current_term.max(1);
        let entry =
            self.propose_signed(&mut candidate, term, molten_vault_core::VaultReplicationCommand::IssueLease {
                lease: lease.clone(),
                actor: input.actor.to_owned(),
            })?;
        self.commit_candidate_locked(&mut guard, candidate)?;
        Ok((lease, entry))
    }

    /// Validate an ephemeral lease against the current catalog at `now_ms`.
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] if revoked, expired, missing, or mismatched.
    pub fn validate_lease(
        &self,
        lease_id: &str,
        machine: &str,
        unit: &str,
        secret_id: &molten_vault_core::SecretId,
        now_ms: u64,
    ) -> core::result::Result<molten_vault_core::VaultLease, molten_vault_core::SecretError> {
        let guard = self
            .state
            .lock()
            .map_err(|_| molten_vault_core::SecretError::validation("vault store lock poisoned"))?;
        molten_vault_core::validate_lease(&guard.replication.catalog, lease_id, machine, unit, secret_id, now_ms)
            .cloned()
    }

    /// Revoke an ephemeral lease immediately and append to the replicated log.
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] if missing or validation/persistence fails.
    pub fn revoke_lease(
        &self,
        lease_id: &str,
        actor: &str,
        reason: &str,
        now_ms: u64,
    ) -> core::result::Result<
        (molten_vault_core::VaultLease, molten_vault_core::VaultLogEntry),
        molten_vault_core::SecretError,
    > {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| molten_vault_core::SecretError::validation("vault store lock poisoned"))?;
        let mut candidate = guard.replication.clone();
        let term = candidate.current_term.max(1);
        let entry =
            self.propose_signed(&mut candidate, term, molten_vault_core::VaultReplicationCommand::RevokeLease {
                lease_id: lease_id.to_owned(),
                actor: actor.to_owned(),
                reason: reason.to_owned(),
                now_ms,
            })?;
        let lease = candidate
            .catalog
            .get_lease(lease_id)
            .cloned()
            .ok_or_else(|| molten_vault_core::SecretError::NotFound(format!("lease `{lease_id}` not found")))?;
        self.commit_candidate_locked(&mut guard, candidate)?;
        Ok((lease, entry))
    }

    /// Garbage-collect expired leases at `now_ms` via a deterministic replicated log entry so all
    /// replicas preserve identical `catalog_root_blake3` and log-chain continuity across restarts.
    ///
    /// # Errors
    /// Returns a diagnostic if locking, replication, or persistence fails.
    pub fn gc_expired_leases(&self, now_ms: u64) -> core::result::Result<u64, String> {
        let mut guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        let before = guard.replication.catalog.list_leases().len();
        let mut candidate = guard.replication.clone();
        let term = candidate.current_term.max(1);
        let _entry = self
            .propose_signed(&mut candidate, term, molten_vault_core::VaultReplicationCommand::GcExpiredLeases {
                actor: String::from("aspen-vault-gc"),
                now_ms,
            })
            .map_err(|err| format!("failed to replicate lease GC: {err}"))?;
        let after = candidate.catalog.list_leases().len();
        let removed = before.saturating_sub(after) as u64;
        if removed > 0 {
            self.commit_candidate_locked(&mut guard, candidate)
                .map_err(|err| format!("failed to persist lease GC: {err}"))?;
        }
        Ok(removed)
    }

    /// Deterministically list secrets due for rotation at `now_ms`.
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn secrets_due_for_rotation(
        &self,
        max_age_secs_override: Option<u64>,
        now_ms: u64,
    ) -> core::result::Result<Vec<molten_vault_core::DueRotationRecord>, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        Ok(molten_vault_core::secrets_due_for_rotation(
            &guard.replication.catalog,
            max_age_secs_override,
            now_ms,
        ))
    }

    /// Rotate all secrets currently due for rotation monotonically (`v -> v + 1`), committing each
    /// rotation to the replicated log and persisting atomically.
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] on crypto, validation, or persistence errors.
    pub fn rotate_due_secrets(
        &self,
        max_age_secs_override: Option<u64>,
        rekey_only: bool,
        actor: &str,
        now_ms: u64,
    ) -> core::result::Result<
        (Vec<molten_vault_core::RotationNotification>, Vec<molten_vault_core::VaultLogEntry>),
        molten_vault_core::SecretError,
    > {
        molten_vault_core::validate_actor(actor)?;
        let mut guard = self
            .state
            .lock()
            .map_err(|_| molten_vault_core::SecretError::validation("vault store lock poisoned"))?;
        let due =
            molten_vault_core::secrets_due_for_rotation(&guard.replication.catalog, max_age_secs_override, now_ms);
        if due.is_empty() {
            return Ok((Vec::new(), Vec::new()));
        }

        let mut candidate = guard.replication.clone();
        let term = candidate.current_term.max(1);
        let mut notifications = Vec::with_capacity(due.len());
        let mut entries = Vec::with_capacity(due.len());

        for item in due {
            let record = candidate.catalog.get_record(&item.id).cloned().ok_or_else(|| {
                molten_vault_core::SecretError::NotFound(format!("secret `{}` not found", item.id.canonical_string()))
            })?;
            let plaintext = if rekey_only {
                molten_vault_core::open_secret(&self.kek, &record.id, &record.envelope)?
            } else {
                crate::persist::generate_rotated_secret_plaintext()?
            };
            let envelope = self.seal_for_put(&record.id, item.next_version, plaintext.as_bytes(), now_ms)?;
            drop(plaintext);

            let affected_machines = match &record.id.scope {
                molten_vault_core::SecretScope::Machine(machine) => {
                    let mut set = std::collections::BTreeSet::new();
                    set.insert(machine.clone());
                    set
                }
                molten_vault_core::SecretScope::Shared => record.acl.allowed_machines.clone(),
            };
            let notif = molten_vault_core::RotationNotification {
                id: record.id.clone(),
                version: envelope.version,
                ciphertext_blake3: envelope.ciphertext_blake3.clone(),
                affected_machines,
                affected_units: record.acl.allowed_units.clone(),
                updated_by: actor.to_owned(),
                updated_ms: now_ms,
            };
            let entry =
                self.propose_signed(&mut candidate, term, molten_vault_core::VaultReplicationCommand::RotateSecret {
                    id: record.id,
                    envelope,
                    acl: None,
                    actor: actor.to_owned(),
                    now_ms,
                })?;
            notifications.push(notif);
            entries.push(entry);
        }

        self.commit_candidate_locked(&mut guard, candidate)?;
        Ok((notifications, entries))
    }

    /// Advance the local Raft fencing term monotonically (`current_term <= new_term <=
    /// current_term + MAX_TERM_JUMP`).
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] on term regression, excessive jump, or
    /// persistence error.
    pub fn advance_term(&self, new_term: u64) -> core::result::Result<u64, molten_vault_core::SecretError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| molten_vault_core::SecretError::validation("vault store lock poisoned"))?;
        let mut candidate = guard.replication.clone();
        let updated = candidate.advance_term(new_term)?;
        self.commit_candidate_locked(&mut guard, candidate)?;
        Ok(updated)
    }

    /// Return current replication status metadata.
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn replication_status(&self) -> core::result::Result<VaultReplicationStatus, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        let r = &guard.replication;
        Ok(VaultReplicationStatus {
            node_id: r.node_id.clone(),
            current_term: r.current_term,
            last_applied_term: r.last_applied_term,
            last_applied_index: r.last_applied_index,
            snapshot_term: r.snapshot_term,
            snapshot_index: r.snapshot_index,
            catalog_root_blake3: r.catalog_root_blake3.clone(),
            log_len: r.log.len() as u64,
            rv: r.catalog.rv(),
        })
    }

    /// Build an authenticated [`molten_vault_core::VaultPeerDelta`] for a peer catching up from
    /// `peer_last_applied_index` (attaching an Ed25519 signature when `node_signing_key` is
    /// configured).
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn build_peer_delta(
        &self,
        peer_last_applied_index: u64,
        peer_catalog_root: Option<&str>,
    ) -> core::result::Result<molten_vault_core::VaultPeerDelta, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        let mut delta =
            guard
                .replication
                .build_peer_delta(peer_last_applied_index, peer_catalog_root, &self.replication_auth_key);
        if let Some(ref key) = self.node_signing_key
            && let molten_vault_core::VaultPeerDelta::Snapshot { ref mut snapshot, .. } = delta
        {
            let sig = key.sign(&snapshot.canonical_signing_bytes());
            snapshot.signer_signature_hex = Some(hex::encode(sig.to_bytes()));
        }
        Ok(delta)
    }

    /// Verify and atomically apply one authenticated [`molten_vault_core::VaultLogEntry`] against
    /// `allowed_replicas` and `self.replication_auth_key`.
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] on authorization, MAC, fencing, gap, digest, or
    /// persistence failure.
    pub fn apply_replicated_entry(
        &self,
        entry: &molten_vault_core::VaultLogEntry,
        allowed_replicas: &std::collections::BTreeSet<String>,
    ) -> core::result::Result<(), molten_vault_core::SecretError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| molten_vault_core::SecretError::validation("vault store lock poisoned"))?;
        let mut candidate = guard.replication.clone();
        candidate.apply_entry(entry, &self.replication_auth_key, allowed_replicas)?;
        self.commit_candidate_locked(&mut guard, candidate)?;
        Ok(())
    }

    /// Verify and atomically apply an authenticated catch-up [`molten_vault_core::VaultPeerDelta`]
    /// against `allowed_replicas` and `self.replication_auth_key`.
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] on authorization, MAC, schema, fencing, root
    /// digest, or persistence failure.
    pub fn apply_peer_delta(
        &self,
        delta: &molten_vault_core::VaultPeerDelta,
        allowed_replicas: &std::collections::BTreeSet<String>,
    ) -> core::result::Result<u64, molten_vault_core::SecretError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| molten_vault_core::SecretError::validation("vault store lock poisoned"))?;
        let mut candidate = guard.replication.clone();
        let applied = candidate.apply_peer_delta(delta, &self.replication_auth_key, allowed_replicas)?;
        if applied > 0 {
            self.commit_candidate_locked(&mut guard, candidate)?;
        }
        Ok(applied)
    }

    /// Compact retained log entries up to `compact_index` so trailing peers sync via verified
    /// snapshot.
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] if `compact_index` exceeds `last_applied_index`
    /// or persistence fails.
    pub fn compact_log_through(&self, compact_index: u64) -> core::result::Result<u64, molten_vault_core::SecretError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| molten_vault_core::SecretError::validation("vault store lock poisoned"))?;
        let mut candidate = guard.replication.clone();
        let evicted = candidate.compact_through(compact_index)?;
        self.commit_candidate_locked(&mut guard, candidate)?;
        Ok(evicted)
    }

    /// List secret metadata (no ciphertexts, no plaintext), revoked machines, and catalog rv.
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn list_metadata(
        &self,
    ) -> core::result::Result<
        (Vec<molten_vault_core::SecretMetadata>, Vec<molten_vault_core::MachineRevocation>, u64),
        String,
    > {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        Ok((
            guard.replication.catalog.list_metadata(),
            guard.replication.catalog.revoked_machines(),
            guard.replication.catalog.rv(),
        ))
    }

    /// Return current vault health counters.
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn health_summary(&self) -> core::result::Result<VaultHealthSummary, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        let now_ms = crate::now_unix_ms();
        Ok(VaultHealthSummary {
            secret_count: guard.replication.catalog.secret_count(),
            revoked_machine_count: guard.replication.catalog.revoked_machines().len() as u64,
            audit_count: guard.replication.catalog.audit_len(),
            rv: guard.replication.catalog.rv(),
            catalog_root_blake3: guard.replication.catalog_root_blake3.clone(),
            current_term: guard.replication.current_term,
            last_applied_index: guard.replication.last_applied_index,
            active_lease_count: guard.replication.catalog.active_lease_count(now_ms),
        })
    }

    /// Return the most recent `limit` audit events.
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn audit_log(&self, limit: u64) -> core::result::Result<Vec<molten_vault_core::SecretAuditEvent>, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        Ok(guard.replication.catalog.audit_log(limit))
    }

    /// Return the most recent `limit` recorded signed reveal receipts.
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn reveal_receipts(
        &self,
        limit: u64,
    ) -> core::result::Result<Vec<molten_vault_core::VaultRevealReceipt>, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        Ok(guard.replication.catalog.reveal_receipts(limit))
    }

    /// Serialize the current encrypted catalog for Raft snapshot replication (never plaintext).
    ///
    /// # Errors
    /// Returns a diagnostic if locking, encoding, or size bounds fail.
    pub fn snapshot_bytes(&self) -> core::result::Result<Vec<u8>, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        let wrapper = crate::persist::VaultCatalogFile::with_catalog(guard.replication.catalog.clone());
        let encoded =
            serde_json::to_vec(&wrapper).map_err(|err| format!("cannot encode vault catalog snapshot: {err}"))?;
        if (encoded.len() as u64) > crate::persist::MAX_VAULT_CATALOG_BYTES {
            return Err(format!(
                "vault catalog snapshot {} bytes exceeds {}-byte bound",
                encoded.len(),
                crate::persist::MAX_VAULT_CATALOG_BYTES
            ));
        }
        Ok(encoded)
    }

    /// Atomically replace the catalog from a verified snapshot.
    ///
    /// # Errors
    /// Returns a diagnostic if decoding, validation, or persistence fails.
    pub fn restore_snapshot_bytes(&self, bytes: &[u8]) -> core::result::Result<(), String> {
        if (bytes.len() as u64) > crate::persist::MAX_VAULT_CATALOG_BYTES {
            return Err(format!(
                "vault catalog snapshot {} bytes exceeds {}-byte bound",
                bytes.len(),
                crate::persist::MAX_VAULT_CATALOG_BYTES
            ));
        }
        let catalog = crate::persist::decode_and_validate_catalog(bytes, std::path::Path::new("<snapshot>"))?;
        let mut guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        let node_id = guard.replication.node_id.clone();
        let candidate = molten_vault_core::VaultReplicationState::from_existing_catalog(node_id, catalog)
            .map_err(|err| format!("cannot rebuild replication state from snapshot: {err}"))?;
        let next_seq = guard.stage_seq.saturating_add(1);
        crate::persist::persist_replication_atomic(&self.repl_path, &self.file_path, &candidate, next_seq)?;
        guard.stage_seq = next_seq;
        guard.replication = candidate;
        Ok(())
    }

    fn propose_signed(
        &self,
        candidate: &mut molten_vault_core::VaultReplicationState,
        term: u64,
        command: molten_vault_core::VaultReplicationCommand,
    ) -> core::result::Result<molten_vault_core::VaultLogEntry, molten_vault_core::SecretError> {
        let mut entry = candidate.propose_and_apply(term, &self.replication_auth_key, command)?;
        if let Some(ref key) = self.node_signing_key {
            let sig = key.sign(&entry.canonical_signing_bytes());
            let sig_hex = hex::encode(sig.to_bytes());
            candidate.attach_tail_leader_signature(entry.index, sig_hex.clone());
            entry.leader_signature_hex = Some(sig_hex);
        }
        Ok(entry)
    }

    fn commit_candidate_locked(
        &self,
        guard: &mut StoreState,
        candidate: molten_vault_core::VaultReplicationState,
    ) -> core::result::Result<(), molten_vault_core::SecretError> {
        let next_seq = guard.stage_seq.saturating_add(1);
        crate::persist::persist_replication_atomic(&self.repl_path, &self.file_path, &candidate, next_seq)
            .map_err(molten_vault_core::SecretError::validation)?;
        guard.stage_seq = next_seq;
        guard.replication = candidate;
        Ok(())
    }
}

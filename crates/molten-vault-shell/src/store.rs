//! Durable, thread-safe Vault Authority store backed by `molten-vault-core`.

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
}

#[derive(Debug)]
struct StoreState {
    catalog: molten_vault_core::SecretCatalog,
    stage_seq: u64,
}

/// Thread-safe, durable Aspen Vault Authority catalog + in-memory Cluster KEK.
#[derive(Debug)]
pub struct VaultStore {
    file_path: std::path::PathBuf,
    kek: molten_vault_core::ClusterKek,
    capability_key: molten_vault_core::CapabilityAuthorityKey,
    state: std::sync::Mutex<StoreState>,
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
        std::fs::create_dir_all(state_dir)
            .map_err(|err| format!("cannot create vault state dir {}: {err}", state_dir.display()))?;
        let file_path = state_dir.join(crate::persist::VAULT_CATALOG_FILENAME);
        let catalog = crate::persist::load_catalog_if_present(&file_path)?;
        let capability_key = molten_vault_core::CapabilityAuthorityKey::derive_from_kek(&kek);
        Ok(Self {
            file_path,
            kek,
            capability_key,
            state: std::sync::Mutex::new(StoreState { catalog, stage_seq: 0 }),
        })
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

    /// Path to the encrypted catalog file on disk.
    #[must_use]
    pub fn catalog_path(&self) -> &std::path::Path {
        &self.file_path
    }

    /// True if `id` already exists in the catalog.
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn contains_secret(&self, id: &molten_vault_core::SecretId) -> core::result::Result<bool, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        Ok(guard.catalog.contains_secret(id))
    }

    /// Next monotonic version expected for `id`.
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn next_version(&self, id: &molten_vault_core::SecretId) -> core::result::Result<u64, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        Ok(guard.catalog.next_version(id))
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
        Ok(guard.catalog.current_acl(id).cloned())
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

    /// Commit a sealed envelope and ACL to the catalog and persist atomically.
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] on validation, version, or persistence error.
    pub fn put_or_rotate(
        &self,
        input: molten_vault_core::PutSecretInput<'_>,
    ) -> core::result::Result<molten_vault_core::RotationNotification, molten_vault_core::SecretError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| molten_vault_core::SecretError::validation("vault store lock poisoned"))?;
        let mut candidate = guard.catalog.clone();
        let notification = candidate.put_or_rotate(input)?;
        let next_seq = guard.stage_seq.saturating_add(1);
        crate::persist::persist_catalog_atomic(&self.file_path, &candidate, next_seq)
            .map_err(molten_vault_core::SecretError::validation)?;
        guard.stage_seq = next_seq;
        guard.catalog = candidate;
        Ok(notification)
    }

    /// Authorize `(machine, unit)` (plus optional capability token) for `id`, persist the audit
    /// event, and open the envelope on success.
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
        let auth_result = {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| molten_vault_core::SecretError::validation("vault store lock poisoned"))?;
            let result = guard.catalog.authorize_fetch_with_capability(&molten_vault_core::FetchAuthorizationInput {
                id,
                machine,
                unit,
                capability_token,
                capability_key: Some(&self.capability_key),
                now_ms,
            });
            let next_seq = guard.stage_seq.saturating_add(1);
            if crate::persist::persist_catalog_atomic(&self.file_path, &guard.catalog, next_seq).is_ok() {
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
            guard.catalog.record_external_fetch_denial(id, machine, unit, reason, now_ms);
            let next_seq = guard.stage_seq.saturating_add(1);
            if crate::persist::persist_catalog_atomic(&self.file_path, &guard.catalog, next_seq).is_ok() {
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
            guard.catalog.record_uki_attestation_denial(id, machine, unit, reason, now_ms);
            let next_seq = guard.stage_seq.saturating_add(1);
            if crate::persist::persist_catalog_atomic(&self.file_path, &guard.catalog, next_seq).is_ok() {
                guard.stage_seq = next_seq;
            }
        }
    }

    /// Revoke a machine immediately and persist atomically.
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
        let mut guard = self
            .state
            .lock()
            .map_err(|_| molten_vault_core::SecretError::validation("vault store lock poisoned"))?;
        let mut candidate = guard.catalog.clone();
        let record = candidate.revoke_machine(machine, actor, reason, now_ms)?;
        let next_seq = guard.stage_seq.saturating_add(1);
        crate::persist::persist_catalog_atomic(&self.file_path, &candidate, next_seq)
            .map_err(molten_vault_core::SecretError::validation)?;
        guard.stage_seq = next_seq;
        guard.catalog = candidate;
        Ok(record)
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
        let mut guard = self
            .state
            .lock()
            .map_err(|_| molten_vault_core::SecretError::validation("vault store lock poisoned"))?;
        let mut candidate = guard.catalog.clone();
        let was_revoked = candidate.restore_machine(machine, actor, now_ms)?;
        let next_seq = guard.stage_seq.saturating_add(1);
        crate::persist::persist_catalog_atomic(&self.file_path, &candidate, next_seq)
            .map_err(molten_vault_core::SecretError::validation)?;
        guard.stage_seq = next_seq;
        guard.catalog = candidate;
        Ok(was_revoked)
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
        Ok((guard.catalog.list_metadata(), guard.catalog.revoked_machines(), guard.catalog.rv()))
    }

    /// Return current vault health counters.
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn health_summary(&self) -> core::result::Result<VaultHealthSummary, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        Ok(VaultHealthSummary {
            secret_count: guard.catalog.secret_count(),
            revoked_machine_count: guard.catalog.revoked_machines().len() as u64,
            audit_count: guard.catalog.audit_len(),
            rv: guard.catalog.rv(),
        })
    }

    /// Return the most recent `limit` audit events.
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn audit_log(&self, limit: u64) -> core::result::Result<Vec<molten_vault_core::SecretAuditEvent>, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        Ok(guard.catalog.audit_log(limit))
    }

    /// Serialize the current encrypted catalog for Raft snapshot replication (never plaintext).
    ///
    /// # Errors
    /// Returns a diagnostic if locking, encoding, or size bounds fail.
    pub fn snapshot_bytes(&self) -> core::result::Result<Vec<u8>, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        let wrapper = crate::persist::VaultCatalogFile::with_catalog(guard.catalog.clone());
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
        let next_seq = guard.stage_seq.saturating_add(1);
        crate::persist::persist_catalog_atomic(&self.file_path, &catalog, next_seq)?;
        guard.stage_seq = next_seq;
        guard.catalog = catalog;
        Ok(())
    }
}

//! Read-only metadata, audit, health, watermark, and snapshot queries for [`super::SecretStore`].

impl super::SecretStore {
    /// Last applied Raft `(log_index, term)` watermark.
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn raft_watermark(&self) -> core::result::Result<(u64, u64), String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        Ok((guard.state_machine.last_applied_index(), guard.state_machine.last_applied_term()))
    }

    /// True if an offline break-glass recovery requires a mandatory fresh KEK rotation.
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn mandatory_kek_rotation_required(&self) -> core::result::Result<bool, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        Ok(guard.state_machine.mandatory_kek_rotation_required())
    }

    /// Take an integrity-protected [`molten_vault_core::CatalogSnapshot`] of the replicated state
    /// machine.
    ///
    /// # Errors
    /// Returns a diagnostic if locking fails.
    pub fn state_machine_snapshot(&self) -> core::result::Result<molten_vault_core::CatalogSnapshot, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        Ok(guard.state_machine.snapshot())
    }

    /// True if `id` already exists in the catalog.
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn contains_secret(&self, id: &molten_vault_core::SecretId) -> core::result::Result<bool, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        Ok(guard.state_machine.catalog().contains_secret(id))
    }

    /// Next monotonic version expected for `id`.
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn next_version(&self, id: &molten_vault_core::SecretId) -> core::result::Result<u64, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        Ok(guard.state_machine.catalog().next_version(id))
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
        Ok(guard.state_machine.catalog().current_acl(id).cloned())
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
        let catalog = guard.state_machine.catalog();
        Ok((catalog.list_metadata(), catalog.revoked_machines(), catalog.rv()))
    }

    /// Return current vault health counters.
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn health_summary(&self) -> core::result::Result<super::AuthorityHealthSummary, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        let catalog = guard.state_machine.catalog();
        Ok(super::AuthorityHealthSummary {
            secret_count: catalog.secret_count(),
            revoked_machine_count: catalog.revoked_machines().len() as u64,
            audit_count: catalog.audit_len(),
            rv: catalog.rv(),
        })
    }

    /// Return the most recent `max_events` audit events.
    ///
    /// # Errors
    /// Returns a diagnostic if the store lock is poisoned.
    pub fn audit_log(&self, max_events: u64) -> core::result::Result<Vec<molten_vault_core::SecretAuditEvent>, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        Ok(guard.state_machine.catalog().audit_log(max_events))
    }

    /// Serialize the current encrypted catalog for Raft snapshot replication (never plaintext).
    ///
    /// # Errors
    /// Returns a diagnostic if locking, encoding, or size bounds fail.
    pub fn snapshot_bytes(&self) -> core::result::Result<Vec<u8>, String> {
        let guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        let wrapper = crate::storage::inventory::SecretCatalogFile::with_catalog(guard.state_machine.catalog().clone());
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
}

//! State-mutating operations, reveal authorization, and atomic persistence for
//! [`super::SecretStore`].

/// Parameters for [`super::SecretStore::seal_for_put`].
#[derive(Clone, Copy, Debug)]
pub struct SealForPutRequest<'a> {
    pub id: &'a molten_vault_core::SecretId,
    pub version: u64,
    pub plaintext: &'a [u8],
    pub now_ms: u64,
}

/// Parameters for [`super::SecretStore::authorize_and_open`].
#[derive(Clone, Copy, Debug)]
pub struct AuthorizeOpenRequest<'a> {
    pub id: &'a molten_vault_core::SecretId,
    pub machine: &'a str,
    pub unit: &'a str,
    pub capability_token: Option<&'a str>,
    pub now_ms: u64,
}

impl super::SecretStore {
    /// Deterministically apply a Raft-committed [`molten_vault_core::CatalogLogCommand`] with
    /// monotonic `(log_index, term)` fencing and atomic persistence + audit journaling.
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] on stale term/index, command rejection, or
    /// persistence error.
    pub fn apply_committed(
        &self,
        position: molten_vault_core::RaftLogPosition,
        cmd: molten_vault_core::CatalogLogCommand,
    ) -> core::result::Result<molten_vault_core::CatalogApplyOutcome, molten_vault_core::SecretError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| molten_vault_core::SecretError::validation("vault store lock poisoned"))?;
        let mut candidate = guard.state_machine.clone();
        let outcome = candidate.apply_committed(position, cmd)?;
        let next_seq = guard.stage_seq.saturating_add(1);
        self.persist_all(&candidate, next_seq).map_err(molten_vault_core::SecretError::validation)?;
        guard.stage_seq = next_seq;
        guard.state_machine = candidate;
        Ok(outcome)
    }

    /// Fail-closed principal/grant/epoch-checked reveal authorization + envelope decryption.
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] on stale state, revoked principal/grant, ACL
    /// denial, or decryption failure.
    pub fn authorize_reveal(
        &self,
        input: &molten_vault_core::RevealAuthorizationInput<'_>,
    ) -> core::result::Result<
        (molten_vault_core::AuthorizedFetch, molten_vault_core::SecretPlaintext),
        molten_vault_core::SecretError,
    > {
        let auth_result = {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| molten_vault_core::SecretError::validation("vault store lock poisoned"))?;
            let result = guard.state_machine.authorize_reveal(input);
            let next_seq = guard.stage_seq.saturating_add(1);
            if self.persist_all(&guard.state_machine, next_seq).is_ok() {
                guard.stage_seq = next_seq;
            }
            result
        };
        let authorized = auth_result?;
        let plaintext = molten_vault_core::open_secret(&self.kek, &authorized.id, &authorized.envelope)?;
        Ok((authorized, plaintext))
    }

    /// Verify and atomically install a replicated [`molten_vault_core::CatalogSnapshot`].
    ///
    /// # Errors
    /// Returns a diagnostic if verification or persistence fails.
    pub fn restore_state_machine_snapshot(
        &self,
        snapshot: molten_vault_core::CatalogSnapshot,
    ) -> core::result::Result<(), String> {
        let restored = molten_vault_core::CatalogStateMachine::restore(snapshot)
            .map_err(|err| format!("vault snapshot verification failed: {err}"))?;
        let mut guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        let next_seq = guard.stage_seq.saturating_add(1);
        self.persist_all(&restored, next_seq)?;
        guard.stage_seq = next_seq;
        guard.state_machine = restored;
        Ok(())
    }

    /// Seal `plaintext` into an [`molten_vault_core::EnvelopeCiphertext`] using fresh CSPRNG
    /// entropy.
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] on invalid input or encryption failure.
    pub fn seal_for_put(
        &self,
        request: SealForPutRequest<'_>,
    ) -> core::result::Result<molten_vault_core::EnvelopeCiphertext, molten_vault_core::SecretError> {
        let entropy = crate::persist::generate_envelope_entropy()?;
        molten_vault_core::seal_secret(molten_vault_core::SealRequest {
            kek: &self.kek,
            id: request.id,
            version: request.version,
            plaintext: request.plaintext,
            now_ms: request.now_ms,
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
        let mut candidate = guard.state_machine.clone();
        let notification = candidate.catalog_mut().put_or_rotate(input)?;
        let next_seq = guard.stage_seq.saturating_add(1);
        self.persist_all(&candidate, next_seq).map_err(molten_vault_core::SecretError::validation)?;
        guard.stage_seq = next_seq;
        guard.state_machine = candidate;
        Ok(notification)
    }

    /// Authorize `(machine, unit)` (plus optional capability token) for `id`, persist the audit
    /// event, and open the envelope on success.
    ///
    /// Enforces principal and grant revocation checks through
    /// [`molten_vault_core::CatalogStateMachine::authorize_reveal`].
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] if unauthorized, revoked, missing, or decryption
    /// fails.
    pub fn authorize_and_open(
        &self,
        request: AuthorizeOpenRequest<'_>,
    ) -> core::result::Result<
        (molten_vault_core::AuthorizedFetch, molten_vault_core::SecretPlaintext),
        molten_vault_core::SecretError,
    > {
        self.authorize_reveal(&molten_vault_core::RevealAuthorizationInput {
            id: request.id,
            principal: request.machine,
            machine: request.machine,
            unit: request.unit,
            grant_id: None,
            capability_token: request.capability_token,
            capability_key: Some(&self.capability_key),
            min_log_index: None,
            expected_kek_epoch: None,
            now_ms: request.now_ms,
        })
    }

    /// Record an external fetch denial (such as machine spoofing or unknown peer) in the audit log.
    pub fn record_external_fetch_denial(&self, input: molten_vault_core::FetchDenialInput<'_>) {
        if let Ok(mut guard) = self.state.lock() {
            guard.state_machine.catalog_mut().record_external_fetch_denial(input);
            let next_seq = guard.stage_seq.saturating_add(1);
            if self.persist_all(&guard.state_machine, next_seq).is_ok() {
                guard.stage_seq = next_seq;
            }
        }
    }

    /// Record an explicit measured-UKI attestation denial (`UkiAttestationDenied`) in the audit
    /// log and persist atomically.
    pub fn record_uki_attestation_denial(&self, input: molten_vault_core::FetchDenialInput<'_>) {
        if let Ok(mut guard) = self.state.lock() {
            guard.state_machine.catalog_mut().record_uki_attestation_denial(input);
            let next_seq = guard.stage_seq.saturating_add(1);
            if self.persist_all(&guard.state_machine, next_seq).is_ok() {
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
        input: molten_vault_core::RevokeMachineInput<'_>,
    ) -> core::result::Result<molten_vault_core::MachineRevocation, molten_vault_core::SecretError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| molten_vault_core::SecretError::validation("vault store lock poisoned"))?;
        let mut candidate = guard.state_machine.clone();
        let record = candidate.catalog_mut().revoke_machine(input)?;
        let next_seq = guard.stage_seq.saturating_add(1);
        self.persist_all(&candidate, next_seq).map_err(molten_vault_core::SecretError::validation)?;
        guard.stage_seq = next_seq;
        guard.state_machine = candidate;
        Ok(record)
    }

    /// Restore a previously revoked machine and persist atomically.
    ///
    /// # Errors
    /// Returns [`molten_vault_core::SecretError`] on invalid inputs or persistence failure.
    pub fn restore_machine(
        &self,
        input: molten_vault_core::RestoreMachineInput<'_>,
    ) -> core::result::Result<bool, molten_vault_core::SecretError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| molten_vault_core::SecretError::validation("vault store lock poisoned"))?;
        let mut candidate = guard.state_machine.clone();
        let was_revoked = candidate.catalog_mut().restore_machine(input)?;
        let next_seq = guard.stage_seq.saturating_add(1);
        self.persist_all(&candidate, next_seq).map_err(molten_vault_core::SecretError::validation)?;
        guard.stage_seq = next_seq;
        guard.state_machine = candidate;
        Ok(was_revoked)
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
        let catalog =
            crate::storage::inventory::decode_and_validate_catalog(bytes, std::path::Path::new("<snapshot>"))?;
        let mut guard = self.state.lock().map_err(|_| String::from("vault store lock poisoned"))?;
        let mut candidate = guard.state_machine.clone();
        *candidate.catalog_mut() = catalog;
        let next_seq = guard.stage_seq.saturating_add(1);
        self.persist_all(&candidate, next_seq)?;
        guard.stage_seq = next_seq;
        guard.state_machine = candidate;
        Ok(())
    }
}

//! Secret put/rotate and machine revocation/restoration mutations on [`super::SecretCatalog`].

impl super::SecretCatalog {
    /// Insert a new secret (`version == 1`) or rotate an existing secret (`version == prev + 1`).
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on invalid inputs, version rollback/skip, or
    /// capacity limit.
    pub fn put_or_rotate(
        &mut self,
        input: super::PutSecretInput<'_>,
    ) -> core::result::Result<crate::policy::RotationNotification, crate::identity::SecretError> {
        input.id.validate()?;
        crate::identity::validate_actor(input.actor)?;
        input.acl.validate(&input.id.scope)?;
        input.envelope.validate(&input.id)?;

        let key = input.id.canonical_string();
        let existing = self.entries.get(&key);
        let expected_version = existing.map_or(1, |rec| rec.envelope.version.saturating_add(1));
        if input.envelope.version != expected_version {
            return Err(crate::identity::SecretError::VersionMismatch {
                expected: expected_version,
                provided: input.envelope.version,
            });
        }
        if existing.is_none() && (self.entries.len() as u64) >= crate::policy::MAX_SECRETS {
            return Err(crate::identity::SecretError::CapacityExceeded(alloc::format!(
                "secret catalog reached maximum capacity of {} secrets",
                crate::policy::MAX_SECRETS
            )));
        }

        let created_ms = existing.map_or(input.now_ms, |rec| rec.created_ms);
        let action = if existing.is_some() {
            crate::journal::SecretAuditAction::Rotate
        } else {
            crate::journal::SecretAuditAction::Put
        };

        let affected_machines = affected_machines_for(&input.id.scope, &input.acl);
        let affected_units = input.acl.allowed_units.clone();
        let version = input.envelope.version;
        let ciphertext_blake3 = input.envelope.ciphertext_blake3.clone();

        self.entries.insert(key, crate::policy::SecretRecord {
            id: input.id.clone(),
            envelope: input.envelope,
            acl: input.acl,
            created_ms,
            updated_by: alloc::string::String::from(input.actor),
            updated_ms: input.now_ms,
        });
        self.rv = self.rv.saturating_add(1);
        self.push_audit(crate::journal::SecretAuditEvent {
            seq: 0,
            timestamp_ms: input.now_ms,
            action,
            outcome: crate::journal::SecretAuditOutcome::Allowed,
            secret_id: Some(input.id.clone()),
            version: Some(version),
            machine: None,
            unit: None,
            actor: Some(alloc::string::String::from(input.actor)),
        });

        Ok(crate::policy::RotationNotification {
            id: input.id,
            version,
            ciphertext_blake3,
            affected_machines,
            affected_units,
            updated_by: alloc::string::String::from(input.actor),
            updated_ms: input.now_ms,
        })
    }

    /// Instantly revoke a machine so all subsequent secret fetches from it are denied.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] on invalid inputs.
    pub fn revoke_machine(
        &mut self,
        machine: &str,
        actor: &str,
        reason: &str,
        now_ms: u64,
    ) -> core::result::Result<crate::policy::MachineRevocation, crate::identity::SecretError> {
        crate::identity::validate_slug("machine", machine)?;
        crate::identity::validate_actor(actor)?;
        crate::identity::validate_reason(reason)?;

        let record = crate::policy::MachineRevocation {
            machine: alloc::string::String::from(machine),
            actor: alloc::string::String::from(actor),
            reason: alloc::string::String::from(reason),
            revoked_ms: now_ms,
        };
        self.revoked_machines.insert(alloc::string::String::from(machine), record.clone());
        let lease_revoke_reason = bounded_lease_revoke_reason(reason);
        for lease in self.leases.values_mut() {
            if lease.machine == machine && !lease.revoked {
                lease.revoked = true;
                lease.revoked_ms = Some(now_ms);
                lease.revoke_reason = Some(lease_revoke_reason.clone());
            }
        }
        self.rv = self.rv.saturating_add(1);
        self.push_audit(crate::journal::SecretAuditEvent {
            seq: 0,
            timestamp_ms: now_ms,
            action: crate::journal::SecretAuditAction::RevokeMachine,
            outcome: crate::journal::SecretAuditOutcome::Allowed,
            secret_id: None,
            version: None,
            machine: Some(alloc::string::String::from(machine)),
            unit: None,
            actor: Some(alloc::string::String::from(actor)),
        });
        Ok(record)
    }

    /// Restore a previously revoked machine. Returns `true` if it was revoked.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] on invalid inputs.
    pub fn restore_machine(
        &mut self,
        machine: &str,
        actor: &str,
        now_ms: u64,
    ) -> core::result::Result<bool, crate::identity::SecretError> {
        crate::identity::validate_slug("machine", machine)?;
        crate::identity::validate_actor(actor)?;

        let was_revoked = self.revoked_machines.remove(machine).is_some();
        self.rv = self.rv.saturating_add(1);
        self.push_audit(crate::journal::SecretAuditEvent {
            seq: 0,
            timestamp_ms: now_ms,
            action: crate::journal::SecretAuditAction::RestoreMachine,
            outcome: crate::journal::SecretAuditOutcome::Allowed,
            secret_id: None,
            version: None,
            machine: Some(alloc::string::String::from(machine)),
            unit: None,
            actor: Some(alloc::string::String::from(actor)),
        });
        Ok(was_revoked)
    }

    /// Issue a deterministic, clock-injected ephemeral lease bound to `(secret_id, machine, unit)`.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on validation failure, machine revocation, missing
    /// secret, ACL denial, TTL exceeding `acl.max_lease_secs`, or lease capacity overflow.
    pub fn issue_lease(
        &mut self,
        input: &crate::lease::IssueLeaseInput<'_>,
    ) -> core::result::Result<crate::lease::VaultLease, crate::identity::SecretError> {
        input.id.validate()?;
        crate::identity::validate_slug("lease.machine", input.machine)?;
        crate::identity::validate_unit_name(input.unit)?;
        crate::identity::validate_actor(input.actor)?;

        if self.revoked_machines.contains_key(input.machine) {
            return Err(crate::identity::SecretError::MachineRevoked(alloc::format!(
                "machine `{}` is revoked",
                input.machine
            )));
        }

        let key = input.id.canonical_string();
        let Some(record) = self.entries.get(&key) else {
            return Err(crate::identity::SecretError::NotFound(alloc::format!("secret `{key}` not found")));
        };
        let is_machine_allowed = match &input.id.scope {
            crate::identity::SecretScope::Machine(owner) => owner == input.machine,
            crate::identity::SecretScope::Shared => record.acl.allowed_machines.contains(input.machine),
        };
        if !is_machine_allowed {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "machine `{}` is not authorized for `{key}`",
                input.machine
            )));
        }
        if !record.acl.allowed_units.contains(input.unit) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "unit `{}` is not authorized for `{key}`",
                input.unit
            )));
        }

        let ttl_secs = input.requested_ttl_secs.unwrap_or(record.acl.max_lease_secs);
        if ttl_secs == 0 || ttl_secs > record.acl.max_lease_secs {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "lease ttl_secs must be between 1 and secret max_lease_secs ({})",
                record.acl.max_lease_secs
            )));
        }
        if (self.leases.len() as u64) >= crate::lease::MAX_ACTIVE_LEASES {
            return Err(crate::identity::SecretError::CapacityExceeded(alloc::format!(
                "active lease table reached maximum capacity of {}",
                crate::lease::MAX_ACTIVE_LEASES
            )));
        }

        let seq = if self.next_lease_seq == 0 {
            1
        } else {
            self.next_lease_seq
        };
        self.next_lease_seq = seq.saturating_add(1);

        let lease_id = crate::lease::deterministic_lease_id(
            input.id,
            record.envelope.version,
            input.machine,
            input.unit,
            input.now_ms,
            seq,
        );
        let expires_ms = input.now_ms.saturating_add(ttl_secs.saturating_mul(1_000));
        let lease = crate::lease::VaultLease {
            schema: alloc::string::String::from(crate::lease::VAULT_LEASE_SCHEMA),
            lease_id: lease_id.clone(),
            secret_id: input.id.clone(),
            secret_version: record.envelope.version,
            machine: alloc::string::String::from(input.machine),
            unit: alloc::string::String::from(input.unit),
            issued_ms: input.now_ms,
            expires_ms,
            ttl_secs,
            revoked: false,
            revoked_ms: None,
            revoke_reason: None,
        };
        lease.validate()?;
        self.leases.insert(lease_id, lease.clone());
        self.rv = self.rv.saturating_add(1);
        self.push_audit(crate::journal::SecretAuditEvent {
            seq: 0,
            timestamp_ms: input.now_ms,
            action: crate::journal::SecretAuditAction::IssueLease,
            outcome: crate::journal::SecretAuditOutcome::Allowed,
            secret_id: Some(input.id.clone()),
            version: Some(lease.secret_version),
            machine: Some(lease.machine.clone()),
            unit: Some(lease.unit.clone()),
            actor: Some(alloc::string::String::from(input.actor)),
        });
        Ok(lease)
    }

    /// Apply a pre-constructed [`crate::lease::VaultLease`] arriving via replicated log entry.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on validation, revocation, missing secret, ACL, or
    /// duplicate lease ID errors.
    pub fn apply_replicated_lease(
        &mut self,
        lease: crate::lease::VaultLease,
        actor: &str,
    ) -> core::result::Result<crate::lease::VaultLease, crate::identity::SecretError> {
        lease.validate()?;
        crate::identity::validate_actor(actor)?;
        if self.revoked_machines.contains_key(&lease.machine) {
            return Err(crate::identity::SecretError::MachineRevoked(alloc::format!(
                "machine `{}` is revoked",
                lease.machine
            )));
        }
        let key = lease.secret_id.canonical_string();
        let Some(record) = self.entries.get(&key) else {
            return Err(crate::identity::SecretError::NotFound(alloc::format!("secret `{key}` not found")));
        };
        let is_machine_allowed = match &lease.secret_id.scope {
            crate::identity::SecretScope::Machine(owner) => owner == &lease.machine,
            crate::identity::SecretScope::Shared => record.acl.allowed_machines.contains(&lease.machine),
        };
        if !is_machine_allowed || !record.acl.allowed_units.contains(&lease.unit) {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "replicated lease for `{}@{}` is not authorized for `{key}`",
                lease.machine,
                lease.unit
            )));
        }
        if lease.ttl_secs > record.acl.max_lease_secs {
            return Err(crate::identity::SecretError::validation("replicated lease ttl exceeds ACL max_lease_secs"));
        }
        if self.leases.contains_key(&lease.lease_id) {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "duplicate lease_id `{}`",
                lease.lease_id
            )));
        }
        if (self.leases.len() as u64) >= crate::lease::MAX_ACTIVE_LEASES {
            return Err(crate::identity::SecretError::CapacityExceeded(alloc::format!(
                "active lease table reached maximum capacity of {}",
                crate::lease::MAX_ACTIVE_LEASES
            )));
        }
        self.next_lease_seq = self.next_lease_seq.saturating_add(1);
        self.leases.insert(lease.lease_id.clone(), lease.clone());
        self.rv = self.rv.saturating_add(1);
        self.push_audit(crate::journal::SecretAuditEvent {
            seq: 0,
            timestamp_ms: lease.issued_ms,
            action: crate::journal::SecretAuditAction::IssueLease,
            outcome: crate::journal::SecretAuditOutcome::Allowed,
            secret_id: Some(lease.secret_id.clone()),
            version: Some(lease.secret_version),
            machine: Some(lease.machine.clone()),
            unit: Some(lease.unit.clone()),
            actor: Some(alloc::string::String::from(actor)),
        });
        Ok(lease)
    }

    /// Validate a lease fail-closed at clock-injected `now_ms`.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] if the machine is revoked, the lease does not
    /// exist, is revoked, is expired (`now_ms >= expires_ms`), or does not match `(machine, unit,
    /// secret_id)`.
    pub fn validate_lease(
        &self,
        lease_id: &str,
        machine: &str,
        unit: &str,
        secret_id: &crate::identity::SecretId,
        now_ms: u64,
    ) -> core::result::Result<&crate::lease::VaultLease, crate::identity::SecretError> {
        crate::identity::validate_slug("lease_id", lease_id)?;
        crate::identity::validate_slug("machine", machine)?;
        crate::identity::validate_unit_name(unit)?;
        secret_id.validate()?;

        if self.revoked_machines.contains_key(machine) {
            return Err(crate::identity::SecretError::MachineRevoked(alloc::format!("machine `{machine}` is revoked")));
        }
        let Some(lease) = self.leases.get(lease_id) else {
            return Err(crate::identity::SecretError::NotFound(alloc::format!("lease `{lease_id}` not found")));
        };
        if lease.revoked {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "lease `{lease_id}` has been revoked"
            )));
        }
        if now_ms >= lease.expires_ms {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!("lease `{lease_id}` has expired")));
        }
        if lease.machine != machine {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "lease `{lease_id}` is bound to machine `{}`, not `{machine}`",
                lease.machine
            )));
        }
        if lease.unit != unit {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "lease `{lease_id}` is bound to unit `{}`, not `{unit}`",
                lease.unit
            )));
        }
        if lease.secret_id != *secret_id {
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "lease `{lease_id}` is bound to secret `{}`, not `{}`",
                lease.secret_id.canonical_string(),
                secret_id.canonical_string()
            )));
        }
        Ok(lease)
    }

    /// Revoke a specific lease by `lease_id` immediately.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] if validation fails or `lease_id` is not found.
    pub fn revoke_lease(
        &mut self,
        lease_id: &str,
        actor: &str,
        reason: &str,
        now_ms: u64,
    ) -> core::result::Result<crate::lease::VaultLease, crate::identity::SecretError> {
        crate::identity::validate_slug("lease_id", lease_id)?;
        crate::identity::validate_actor(actor)?;
        crate::identity::validate_reason(reason)?;

        let Some(lease) = self.leases.get_mut(lease_id) else {
            return Err(crate::identity::SecretError::NotFound(alloc::format!("lease `{lease_id}` not found")));
        };
        lease.revoked = true;
        lease.revoked_ms = Some(now_ms);
        lease.revoke_reason = Some(alloc::string::String::from(reason));
        let updated = lease.clone();
        self.rv = self.rv.saturating_add(1);
        self.push_audit(crate::journal::SecretAuditEvent {
            seq: 0,
            timestamp_ms: now_ms,
            action: crate::journal::SecretAuditAction::RevokeLease,
            outcome: crate::journal::SecretAuditOutcome::Allowed,
            secret_id: Some(updated.secret_id.clone()),
            version: Some(updated.secret_version),
            machine: Some(updated.machine.clone()),
            unit: Some(updated.unit.clone()),
            actor: Some(alloc::string::String::from(actor)),
        });
        Ok(updated)
    }

    /// Evict all expired leases (`now_ms >= expires_ms`) deterministically, returning the count
    /// removed.
    pub fn gc_expired_leases(&mut self, now_ms: u64) -> u64 {
        let before = self.leases.len();
        self.leases.retain(|_, lease| now_ms < lease.expires_ms);
        let removed = before.saturating_sub(self.leases.len());
        removed as u64
    }
}

fn bounded_lease_revoke_reason(reason: &str) -> alloc::string::String {
    let prefix = "machine_revoked:";
    let max_len = usize::try_from(crate::identity::MAX_REASON_BYTES).unwrap_or(256);
    let mut out = alloc::string::String::from(prefix);
    for ch in reason.chars() {
        if out.len().saturating_add(ch.len_utf8()) > max_len {
            break;
        }
        out.push(ch);
    }
    out
}

fn affected_machines_for(
    scope: &crate::identity::SecretScope,
    acl: &crate::policy::SecretAcl,
) -> alloc::collections::BTreeSet<alloc::string::String> {
    match scope {
        crate::identity::SecretScope::Machine(machine) => {
            let mut set = alloc::collections::BTreeSet::new();
            set.insert(machine.clone());
            set
        }
        crate::identity::SecretScope::Shared => acl.allowed_machines.clone(),
    }
}

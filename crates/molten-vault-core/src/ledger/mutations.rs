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

        debug_assert_eq!(version, expected_version);
        debug_assert!((self.entries.len() as u64) <= crate::policy::MAX_SECRETS);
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
        input: super::RevokeMachineInput<'_>,
    ) -> core::result::Result<crate::policy::MachineRevocation, crate::identity::SecretError> {
        let super::RevokeMachineInput {
            machine,
            actor,
            reason,
            now_ms,
        } = input;
        crate::identity::validate_slug(crate::identity::FieldName("machine"), machine)?;
        crate::identity::validate_actor(actor)?;
        crate::identity::validate_reason(reason)?;

        let record = crate::policy::MachineRevocation {
            machine: alloc::string::String::from(machine),
            actor: alloc::string::String::from(actor),
            reason: alloc::string::String::from(reason),
            revoked_ms: now_ms,
        };
        self.revoked_machines.insert(alloc::string::String::from(machine), record.clone());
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
        debug_assert!(self.revoked_machines.contains_key(machine));
        debug_assert_eq!(record.machine, machine);
        Ok(record)
    }

    /// Restore a previously revoked machine. Returns `true` if it was revoked.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] on invalid inputs.
    pub fn restore_machine(
        &mut self,
        input: super::RestoreMachineInput<'_>,
    ) -> core::result::Result<bool, crate::identity::SecretError> {
        let super::RestoreMachineInput { machine, actor, now_ms } = input;
        crate::identity::validate_slug(crate::identity::FieldName("machine"), machine)?;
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

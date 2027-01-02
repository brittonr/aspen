//! Snapshot creation, restoration, and invariant validation for [`CatalogStateMachine`].

impl super::CatalogStateMachine {
    /// Create a canonical integrity-protected [`CatalogSnapshot`] of this state machine.
    #[must_use]
    pub fn snapshot(&self) -> super::CatalogSnapshot {
        super::CatalogSnapshot {
            schema: alloc::string::String::from(super::VAULT_STATE_SNAPSHOT_SCHEMA),
            state_digest_blake3: self.canonical_digest_hex(),
            state: self.clone(),
        }
    }

    /// Verify and restore a [`CatalogStateMachine`] from a [`CatalogSnapshot`], failing closed on
    /// any schema mismatch, invariant violation, or digest tampering.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on any validation or integrity failure.
    pub fn restore(snapshot: super::CatalogSnapshot) -> core::result::Result<Self, crate::identity::SecretError> {
        if snapshot.schema != super::VAULT_STATE_SNAPSHOT_SCHEMA {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "unsupported vault snapshot schema `{}` (expected `{}`)",
                snapshot.schema,
                super::VAULT_STATE_SNAPSHOT_SCHEMA
            )));
        }
        super::validate_commitment_hex(
            &snapshot.state_digest_blake3,
            crate::identity::FieldName("state_digest_blake3"),
        )?;
        snapshot.state.validate()?;
        let computed = snapshot.state.canonical_digest_hex();
        if !crate::identity::encoding::ct_eq_str([&computed, &snapshot.state_digest_blake3]) {
            return Err(crate::identity::SecretError::crypto(
                "vault snapshot digest mismatch (tampered or corrupted snapshot)",
            ));
        }
        debug_assert_eq!(snapshot.schema, super::VAULT_STATE_SNAPSHOT_SCHEMA);
        debug_assert_eq!(computed, snapshot.state_digest_blake3);
        Ok(snapshot.state)
    }

    /// Validate every field and bound of this state machine.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on any invariant violation.
    pub fn validate(&self) -> core::result::Result<(), crate::identity::SecretError> {
        if self.kek_epoch == 0 {
            return Err(crate::identity::SecretError::validation("kek_epoch must be >= 1"));
        }
        if let Some(commit) = &self.kek_commitment_blake3 {
            super::validate_commitment_hex(commit, crate::identity::FieldName("kek_commitment_blake3"))?;
        }
        self.custody_policy.validate()?;
        if self.revoked_principals.len() > super::MAX_REVOKED_PRINCIPALS {
            return Err(crate::identity::SecretError::CapacityExceeded(alloc::format!(
                "revoked_principals exceeds {}",
                super::MAX_REVOKED_PRINCIPALS
            )));
        }
        if self.revoked_grants.len() > super::MAX_REVOKED_PRINCIPALS {
            return Err(crate::identity::SecretError::CapacityExceeded(alloc::format!(
                "revoked_grants exceeds {}",
                super::MAX_REVOKED_PRINCIPALS
            )));
        }
        if self.break_glass_receipts.len() > super::MAX_BREAK_GLASS_RECEIPTS {
            return Err(crate::identity::SecretError::CapacityExceeded(alloc::format!(
                "break_glass_receipts exceeds {}",
                super::MAX_BREAK_GLASS_RECEIPTS
            )));
        }
        for (key, share) in &self.custodian_shares {
            if key != &share.custodian_id {
                return Err(crate::identity::SecretError::validation(
                    "custodian_shares map key does not match custodian_id",
                ));
            }
            share.validate(&self.custody_policy)?;
        }
        for (key, rev) in &self.revoked_principals {
            super::validate_principal_label(key)?;
            if key != &rev.principal {
                return Err(crate::identity::SecretError::validation(
                    "revoked_principals map key does not match principal",
                ));
            }
            crate::identity::validate_actor(&rev.actor)?;
            crate::identity::validate_reason(&rev.reason)?;
        }
        for (key, rev) in &self.revoked_grants {
            super::validate_principal_label(key)?;
            if rev.grant_id.as_deref() != Some(key.as_str()) {
                return Err(crate::identity::SecretError::validation("revoked_grants map key does not match grant_id"));
            }
            crate::identity::validate_actor(&rev.actor)?;
            crate::identity::validate_reason(&rev.reason)?;
        }
        for receipt in &self.break_glass_receipts {
            receipt.validate(&self.custody_policy)?;
        }
        self.catalog.validate()?;
        debug_assert!(self.kek_epoch >= 1);
        debug_assert!(self.break_glass_receipts.len() <= super::MAX_BREAK_GLASS_RECEIPTS);
        Ok(())
    }
}

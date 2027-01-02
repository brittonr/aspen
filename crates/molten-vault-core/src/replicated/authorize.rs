//! Fail-closed secret reveal authorization for [`CatalogStateMachine`].

impl super::CatalogStateMachine {
    /// Fail-closed authorization check for revealing a secret to `(principal, machine, unit)`.
    ///
    /// Checks freshness (`min_log_index`, `expected_kek_epoch`), principal revocation, machine
    /// revocation, grant/token revocation, and underlying catalog ACL + capability verification.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on stale state, revoked principal/grant, invalid
    /// capability token, missing secret, or ACL denial.
    pub fn authorize_reveal(
        &mut self,
        input: &super::RevealAuthorizationInput<'_>,
    ) -> core::result::Result<crate::ledger::AuthorizedFetch, crate::identity::SecretError> {
        input.id.validate()?;
        super::validate_principal_label(input.principal)?;
        crate::identity::validate_slug(crate::identity::FieldName("machine"), input.machine)?;
        crate::identity::validate_unit_name(input.unit)?;

        if let Some(min_index) = input.min_log_index
            && self.last_applied_index < min_index
        {
            return self.deny_reveal(
                input,
                "stale_vault_state_index",
                crate::identity::SecretError::Unauthorized(alloc::format!(
                    "vault replica is stale (last_applied_index={} < required={min_index})",
                    self.last_applied_index
                )),
            );
        }
        if let Some(expected_epoch) = input.expected_kek_epoch
            && self.kek_epoch != expected_epoch
        {
            return self.deny_reveal(
                input,
                "stale_kek_epoch",
                crate::identity::SecretError::Unauthorized(alloc::format!(
                    "vault KEK epoch {} does not match required epoch {expected_epoch}",
                    self.kek_epoch
                )),
            );
        }
        self.check_reveal_revocations(input)?;
        debug_assert!(input.min_log_index.is_none_or(|min_index| self.last_applied_index >= min_index));
        debug_assert!(input.expected_kek_epoch.is_none_or(|epoch| self.kek_epoch == epoch));

        self.catalog.authorize_fetch_with_capability(&crate::ledger::FetchAuthorizationInput {
            id: input.id,
            machine: input.machine,
            unit: input.unit,
            capability_token: input.capability_token,
            capability_key: input.capability_key,
            now_ms: input.now_ms,
        })
    }

    fn check_reveal_revocations(
        &mut self,
        input: &super::RevealAuthorizationInput<'_>,
    ) -> core::result::Result<(), crate::identity::SecretError> {
        if self.catalog.is_machine_revoked(input.machine) || self.is_principal_revoked(input.machine) {
            return self.deny_reveal(
                input,
                "machine_revoked",
                crate::identity::SecretError::MachineRevoked(alloc::format!("machine `{}` is revoked", input.machine)),
            );
        }
        if self.is_principal_revoked(input.principal) {
            return self.deny_reveal(
                input,
                "principal_revoked",
                crate::identity::SecretError::Unauthorized(alloc::format!(
                    "principal `{}` is revoked",
                    input.principal
                )),
            );
        }
        if let Some(grant_id) = input.grant_id {
            super::validate_principal_label(grant_id)?;
            if self.is_grant_revoked(grant_id) {
                return self.deny_reveal(
                    input,
                    "grant_revoked",
                    crate::identity::SecretError::Unauthorized(alloc::format!("grant `{grant_id}` is revoked")),
                );
            }
        }
        if let (Some(token), Some(key)) = (input.capability_token, input.capability_key)
            && let Ok(verified) = crate::tokens::verify_capability_token(&crate::tokens::VerifyCapabilityInput {
                key,
                token,
                expected_id: input.id,
                expected_machine: input.machine,
                expected_unit: input.unit,
                now_ms: input.now_ms,
            })
            && self.is_grant_revoked(&verified.claims.token_id)
        {
            return self.deny_reveal(
                input,
                "capability_grant_revoked",
                crate::identity::SecretError::Unauthorized(alloc::format!(
                    "capability grant `{}` is revoked",
                    verified.claims.token_id
                )),
            );
        }
        debug_assert!(!self.catalog.is_machine_revoked(input.machine));
        debug_assert!(!self.is_principal_revoked(input.principal));
        Ok(())
    }

    fn deny_reveal<T>(
        &mut self,
        input: &super::RevealAuthorizationInput<'_>,
        reason: &str,
        error: crate::identity::SecretError,
    ) -> core::result::Result<T, crate::identity::SecretError> {
        self.catalog.record_external_fetch_denial(crate::ledger::FetchDenialInput {
            id: Some(input.id.clone()),
            machine: input.machine,
            unit: Some(input.unit),
            reason,
            now_ms: input.now_ms,
        });
        Err(error)
    }
}

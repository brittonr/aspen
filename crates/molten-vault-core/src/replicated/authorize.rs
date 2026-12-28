//! Fail-closed secret reveal authorization for [`VaultStateMachine`].

use super::RevealAuthorizationInput;
use super::VaultStateMachine;
use super::validate_principal_label;

impl VaultStateMachine {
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
        input: &RevealAuthorizationInput<'_>,
    ) -> core::result::Result<crate::ledger::AuthorizedFetch, crate::identity::SecretError> {
        input.id.validate()?;
        validate_principal_label(input.principal)?;
        crate::identity::validate_slug("machine", input.machine)?;
        crate::identity::validate_unit_name(input.unit)?;

        if let Some(min_index) = input.min_log_index
            && self.last_applied_index < min_index
        {
            self.catalog.record_external_fetch_denial(
                Some(input.id.clone()),
                input.machine,
                Some(input.unit),
                "stale_vault_state_index",
                input.now_ms,
            );
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "vault replica is stale (last_applied_index={} < required={min_index})",
                self.last_applied_index
            )));
        }

        if let Some(expected_epoch) = input.expected_kek_epoch
            && self.kek_epoch != expected_epoch
        {
            self.catalog.record_external_fetch_denial(
                Some(input.id.clone()),
                input.machine,
                Some(input.unit),
                "stale_kek_epoch",
                input.now_ms,
            );
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "vault KEK epoch {} does not match required epoch {expected_epoch}",
                self.kek_epoch
            )));
        }

        if self.catalog.is_machine_revoked(input.machine) {
            self.catalog.record_external_fetch_denial(
                Some(input.id.clone()),
                input.machine,
                Some(input.unit),
                "machine_revoked",
                input.now_ms,
            );
            return Err(crate::identity::SecretError::MachineRevoked(alloc::format!(
                "machine `{}` is revoked",
                input.machine
            )));
        }

        if self.is_principal_revoked(input.principal) {
            self.catalog.record_external_fetch_denial(
                Some(input.id.clone()),
                input.machine,
                Some(input.unit),
                "principal_revoked",
                input.now_ms,
            );
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "principal `{}` is revoked",
                input.principal
            )));
        }

        if self.is_principal_revoked(input.machine) {
            self.catalog.record_external_fetch_denial(
                Some(input.id.clone()),
                input.machine,
                Some(input.unit),
                "machine_revoked",
                input.now_ms,
            );
            return Err(crate::identity::SecretError::MachineRevoked(alloc::format!(
                "machine `{}` is revoked",
                input.machine
            )));
        }

        if let Some(grant_id) = input.grant_id {
            validate_principal_label(grant_id)?;
            if self.is_grant_revoked(grant_id) {
                self.catalog.record_external_fetch_denial(
                    Some(input.id.clone()),
                    input.machine,
                    Some(input.unit),
                    "grant_revoked",
                    input.now_ms,
                );
                return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                    "grant `{grant_id}` is revoked"
                )));
            }
        }

        // Verify capability token grant revocation BEFORE mutating catalog audit state so a
        // revoked capability attempt never leaves a spurious `Allowed` audit event.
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
            self.catalog.record_external_fetch_denial(
                Some(input.id.clone()),
                input.machine,
                Some(input.unit),
                "capability_grant_revoked",
                input.now_ms,
            );
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "capability grant `{}` is revoked",
                verified.claims.token_id
            )));
        }

        self.catalog.authorize_fetch_with_capability(&crate::ledger::FetchAuthorizationInput {
            id: input.id,
            machine: input.machine,
            unit: input.unit,
            capability_token: input.capability_token,
            capability_key: input.capability_key,
            now_ms: input.now_ms,
        })
    }
}

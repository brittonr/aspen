//! Fail-closed fetch authorization and audit recording on [`super::SecretCatalog`].

impl super::SecretCatalog {
    /// Fail-closed authorization check for a machine + unit requesting `id`.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on invalid input, revocation, missing secret, or
    /// unauthorized machine/unit.
    pub fn authorize_fetch(
        &mut self,
        id: &crate::identity::SecretId,
        machine: &str,
        unit: &str,
        now_ms: u64,
    ) -> core::result::Result<super::AuthorizedFetch, crate::identity::SecretError> {
        self.authorize_fetch_with_capability(&super::FetchAuthorizationInput {
            id,
            machine,
            unit,
            capability_token: None,
            capability_key: None,
            now_ms,
        })
    }

    /// Fail-closed authorization check for `(machine, unit)` requesting `id` with an optional
    /// capability token.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError`] on invalid token, revocation, missing secret, or
    /// unauthorized machine/unit.
    pub fn authorize_fetch_with_capability(
        &mut self,
        input: &super::FetchAuthorizationInput<'_>,
    ) -> core::result::Result<super::AuthorizedFetch, crate::identity::SecretError> {
        input.id.validate()?;
        crate::identity::validate_slug("machine", input.machine)?;
        crate::identity::validate_unit_name(input.unit)?;

        let verified_capability = self.verify_optional_capability(input)?;
        let record = self.resolve_authorized_record(input)?;

        let encrypted_ref = crate::attest::build_encrypted_ref(input.id, &record.envelope);
        let claim_ref = verified_capability.as_ref().map(|v| v.claim_ref.clone());
        let reveal_receipt = crate::attest::build_reveal_receipt(&crate::attest::RevealReceiptInput {
            decision: crate::attest::VaultRevealDecision::Pass,
            secret_id: input.id,
            envelope: Some(&record.envelope),
            requester_machine: input.machine,
            requester_unit: input.unit,
            capability_claim_ref: claim_ref,
            reason: None,
            timestamp_ms: input.now_ms,
        });

        self.push_audit(crate::journal::SecretAuditEvent {
            seq: 0,
            timestamp_ms: input.now_ms,
            action: crate::journal::SecretAuditAction::Fetch,
            outcome: crate::journal::SecretAuditOutcome::Allowed,
            secret_id: Some(input.id.clone()),
            version: Some(record.envelope.version),
            machine: Some(alloc::string::String::from(input.machine)),
            unit: Some(alloc::string::String::from(input.unit)),
            actor: None,
        });

        Ok(super::AuthorizedFetch {
            id: input.id.clone(),
            envelope: record.envelope,
            lease_secs: record.acl.max_lease_secs,
            allow_offline_cache: record.acl.allow_offline_cache,
            encrypted_ref,
            reveal_receipt,
            capability: verified_capability,
        })
    }

    /// Record an external fetch denial (e.g. peer machine identity spoofing).
    pub fn record_external_fetch_denial(
        &mut self,
        id: Option<crate::identity::SecretId>,
        machine: &str,
        unit: Option<&str>,
        reason: &str,
        now_ms: u64,
    ) {
        self.push_audit(crate::journal::SecretAuditEvent {
            seq: 0,
            timestamp_ms: now_ms,
            action: crate::journal::SecretAuditAction::Fetch,
            outcome: crate::journal::SecretAuditOutcome::Denied {
                reason: alloc::string::String::from(reason),
            },
            secret_id: id,
            version: None,
            machine: Some(alloc::string::String::from(machine)),
            unit: unit.map(alloc::string::String::from),
            actor: None,
        });
    }

    /// Record an explicit measured-UKI boot-hash attestation denial in the audit log.
    pub fn record_uki_attestation_denial(
        &mut self,
        id: Option<crate::identity::SecretId>,
        machine: &str,
        unit: Option<&str>,
        reason: &str,
        now_ms: u64,
    ) {
        self.push_audit(crate::journal::SecretAuditEvent {
            seq: 0,
            timestamp_ms: now_ms,
            action: crate::journal::SecretAuditAction::UkiAttestationDenied,
            outcome: crate::journal::SecretAuditOutcome::Denied {
                reason: alloc::string::String::from(reason),
            },
            secret_id: id,
            version: None,
            machine: Some(alloc::string::String::from(machine)),
            unit: unit.map(alloc::string::String::from),
            actor: None,
        });
    }

    fn resolve_authorized_record(
        &mut self,
        input: &super::FetchAuthorizationInput<'_>,
    ) -> core::result::Result<crate::policy::SecretRecord, crate::identity::SecretError> {
        if self.revoked_machines.contains_key(input.machine) {
            self.record_fetch_denial(input.id, input.machine, input.unit, "machine_revoked", input.now_ms);
            return Err(crate::identity::SecretError::MachineRevoked(alloc::format!(
                "machine `{}` is revoked",
                input.machine
            )));
        }
        let key = input.id.canonical_string();
        let Some(record) = self.entries.get(&key).cloned() else {
            self.record_fetch_denial(input.id, input.machine, input.unit, "secret_not_found", input.now_ms);
            return Err(crate::identity::SecretError::NotFound(alloc::format!("secret `{key}` not found")));
        };
        let is_machine_allowed = match &input.id.scope {
            crate::identity::SecretScope::Machine(owner) => owner == input.machine,
            crate::identity::SecretScope::Shared => record.acl.allowed_machines.contains(input.machine),
        };
        if !is_machine_allowed {
            self.record_fetch_denial(input.id, input.machine, input.unit, "machine_not_authorized", input.now_ms);
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "machine `{}` is not authorized for `{key}`",
                input.machine
            )));
        }
        if !record.acl.allowed_units.contains(input.unit) {
            self.record_fetch_denial(input.id, input.machine, input.unit, "unit_not_authorized", input.now_ms);
            return Err(crate::identity::SecretError::Unauthorized(alloc::format!(
                "unit `{}` is not authorized for `{key}`",
                input.unit
            )));
        }
        Ok(record)
    }

    fn verify_optional_capability(
        &mut self,
        input: &super::FetchAuthorizationInput<'_>,
    ) -> core::result::Result<Option<crate::tokens::VerifiedCapabilityClaims>, crate::identity::SecretError> {
        let Some(token) = input.capability_token else {
            return Ok(None);
        };
        let Some(key) = input.capability_key else {
            self.record_fetch_denial(
                input.id,
                input.machine,
                input.unit,
                "capability_authority_unconfigured",
                input.now_ms,
            );
            return Err(crate::identity::SecretError::Unauthorized(alloc::string::String::from(
                "capability token presented but capability authority key is not configured",
            )));
        };
        match crate::tokens::verify_capability_token(&crate::tokens::VerifyCapabilityInput {
            key,
            token,
            expected_id: input.id,
            expected_machine: input.machine,
            expected_unit: input.unit,
            now_ms: input.now_ms,
        }) {
            Ok(verified) => Ok(Some(verified)),
            Err(err) => {
                self.record_fetch_denial(input.id, input.machine, input.unit, "capability_token_invalid", input.now_ms);
                Err(err)
            }
        }
    }

    fn record_fetch_denial(
        &mut self,
        id: &crate::identity::SecretId,
        machine: &str,
        unit: &str,
        reason: &str,
        now_ms: u64,
    ) {
        self.push_audit(crate::journal::SecretAuditEvent {
            seq: 0,
            timestamp_ms: now_ms,
            action: crate::journal::SecretAuditAction::Fetch,
            outcome: crate::journal::SecretAuditOutcome::Denied {
                reason: alloc::string::String::from(reason),
            },
            secret_id: Some(id.clone()),
            version: None,
            machine: Some(alloc::string::String::from(machine)),
            unit: Some(alloc::string::String::from(unit)),
            actor: None,
        });
    }
}

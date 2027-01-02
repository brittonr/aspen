//! Secret fetch and measured-UKI verification handlers for [`super::SecretAuthorityService`].

use base64::Engine;

impl super::SecretAuthorityService {
    /// Handle `POST /v1/secrets/fetch` (HTTP) and direct-LAN Iroh ALPN `/onix/secrets/1`.
    #[must_use]
    pub fn handle_fetch(&self, body: &[u8], verified_machine: Option<&str>, now_ms: u64) -> crate::AuthorityResponse {
        self.handle_fetch_with_uki(body, verified_machine, None, now_ms)
    }

    /// Handle `POST /v1/secrets/fetch` with an optional transport-level `X-Aspen-Measured-Uki`
    /// header digest alongside any `measured_uki_blake3` field in the JSON request body.
    #[must_use]
    pub fn handle_fetch_with_uki(
        &self,
        body: &[u8],
        verified_machine: Option<&str>,
        header_measured_uki: Option<&str>,
        now_ms: u64,
    ) -> crate::AuthorityResponse {
        let parsed: super::payload::FetchSecretBody = match serde_json::from_slice(body) {
            Ok(parsed) => parsed,
            Err(err) => {
                return crate::AuthorityResponse::error(
                    400,
                    "secret_bad_request",
                    format!("invalid secret fetch body: {err}"),
                );
            }
        };
        let id = match parsed.id.into_secret_id() {
            Ok(id) => id,
            Err(err) => return crate::AuthorityResponse::from_secret_error(&err),
        };

        let effective_machine =
            match self.resolve_fetch_machine(&id, &parsed.unit, verified_machine, parsed.machine.as_deref(), now_ms) {
                Ok(machine) => machine,
                Err(resp) => return resp,
            };
        if let Err(resp) = self.verify_fetch_uki(&UkiCheckInput {
            id: &id,
            effective_machine,
            unit: &parsed.unit,
            header_measured_uki,
            body_measured_uki: parsed.measured_uki_blake3.as_deref(),
            now_ms,
        }) {
            return resp;
        }
        debug_assert!(!effective_machine.is_empty());
        debug_assert!(verified_machine.is_none_or(|v| v == effective_machine));
        match self.store.authorize_and_open(crate::AuthorizeOpenRequest {
            id: &id,
            machine: effective_machine,
            unit: &parsed.unit,
            capability_token: parsed.capability_token.as_deref(),
            now_ms,
        }) {
            Ok((authorized, plaintext)) => encode_authorized_response(&authorized, plaintext),
            Err(err) => crate::AuthorityResponse::from_secret_error(&err),
        }
    }

    fn resolve_fetch_machine<'a>(
        &self,
        id: &molten_vault_core::SecretId,
        unit: &str,
        verified_machine: Option<&'a str>,
        requested_machine: Option<&'a str>,
        now_ms: u64,
    ) -> Result<&'a str, crate::AuthorityResponse> {
        match (verified_machine, requested_machine) {
            (Some(verified), Some(requested)) if verified != requested => {
                self.store.record_external_fetch_denial(molten_vault_core::FetchDenialInput {
                    id: Some(id.clone()),
                    machine: verified,
                    unit: Some(unit),
                    reason: "machine_identity_mismatch",
                    now_ms,
                });
                Err(crate::AuthorityResponse::error(
                    403,
                    "secret_machine_spoof",
                    format!("authenticated peer `{verified}` cannot fetch secrets for `{requested}`"),
                ))
            }
            (Some(verified), _) => Ok(verified),
            (None, Some(requested)) => Ok(requested),
            (None, None) => {
                Err(crate::AuthorityResponse::error(400, "secret_validation", "field `machine` is required"))
            }
        }
    }

    fn verify_fetch_uki(&self, input: &UkiCheckInput<'_>) -> Result<(), crate::AuthorityResponse> {
        let effective_uki = super::payload::reconcile_measured_uki(input.header_measured_uki, input.body_measured_uki)
            .map_err(|()| {
                let denial = molten_vault_core::UkiAttestationDenial::MeasurementConflict {
                    machine: String::from(input.effective_machine),
                };
                self.store.record_uki_attestation_denial(molten_vault_core::FetchDenialInput {
                    id: Some(input.id.clone()),
                    machine: input.effective_machine,
                    unit: Some(input.unit),
                    reason: denial.reason_code(),
                    now_ms: input.now_ms,
                });
                crate::AuthorityResponse::error(403, "secret_uki_attestation_denied", denial.to_string())
            })?;
        if let Err(denial) = self.uki_policy.verify(input.effective_machine, effective_uki) {
            self.store.record_uki_attestation_denial(molten_vault_core::FetchDenialInput {
                id: Some(input.id.clone()),
                machine: input.effective_machine,
                unit: Some(input.unit),
                reason: denial.reason_code(),
                now_ms: input.now_ms,
            });
            return Err(crate::AuthorityResponse::error(403, "secret_uki_attestation_denied", denial.to_string()));
        }
        debug_assert!(!input.effective_machine.is_empty());
        debug_assert!(effective_uki.is_some() || !self.uki_policy.require_uki_attestation);
        Ok(())
    }
}

struct UkiCheckInput<'a> {
    id: &'a molten_vault_core::SecretId,
    effective_machine: &'a str,
    unit: &'a str,
    header_measured_uki: Option<&'a str>,
    body_measured_uki: Option<&'a str>,
    now_ms: u64,
}

fn encode_authorized_response(
    authorized: &molten_vault_core::AuthorizedFetch,
    plaintext: molten_vault_core::SecretPlaintext,
) -> crate::AuthorityResponse {
    let mut plaintext_b64 = base64::engine::general_purpose::STANDARD.encode(plaintext.as_bytes());
    drop(plaintext);
    let resp = crate::AuthorityResponse::ok(serde_json::json!({
        "id": authorized.id,
        "id_canonical": authorized.id.canonical_string(),
        "version": authorized.envelope.version,
        "plaintext_b64": plaintext_b64,
        "ciphertext_blake3": authorized.envelope.ciphertext_blake3,
        "aad_blake3": authorized.envelope.aad_blake3,
        "commitment": authorized.encrypted_ref.ciphertext_ref,
        "lease_secs": authorized.lease_secs,
        "allow_offline_cache": authorized.allow_offline_cache,
        "encrypted_ref": authorized.encrypted_ref,
        "reveal_receipt": authorized.reveal_receipt,
    }));
    zeroize::Zeroize::zeroize(&mut plaintext_b64);
    resp
}

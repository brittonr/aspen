//! Secret fetch and measured-UKI verification handlers for [`super::VaultAuthorityService`].

use base64::Engine;

impl super::VaultAuthorityService {
    /// Handle `POST /v1/secrets/fetch` (HTTP) and direct-LAN Iroh ALPN `/onix/secrets/1`.
    #[must_use]
    pub fn handle_fetch(&self, body: &[u8], verified_machine: Option<&str>, now_ms: u64) -> crate::VaultResponse {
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
    ) -> crate::VaultResponse {
        let parsed: super::payload::FetchSecretBody = match serde_json::from_slice(body) {
            Ok(parsed) => parsed,
            Err(err) => {
                return crate::VaultResponse::error(
                    400,
                    "secret_bad_request",
                    format!("invalid secret fetch body: {err}"),
                );
            }
        };
        let id = match parsed.id.into_secret_id() {
            Ok(id) => id,
            Err(err) => return crate::VaultResponse::from_secret_error(&err),
        };

        let effective_machine = match (verified_machine, parsed.machine.as_deref()) {
            (Some(verified), Some(requested)) if verified != requested => {
                self.store.record_external_fetch_denial(
                    Some(id),
                    verified,
                    Some(parsed.unit.as_str()),
                    "machine_identity_mismatch",
                    now_ms,
                );
                return crate::VaultResponse::error(
                    403,
                    "secret_machine_spoof",
                    format!("authenticated peer `{verified}` cannot fetch secrets for `{requested}`"),
                );
            }
            (Some(verified), _) => verified,
            (None, Some(requested)) => requested,
            (None, None) => {
                return crate::VaultResponse::error(400, "secret_validation", "field `machine` is required");
            }
        };

        let effective_uki =
            match super::payload::reconcile_measured_uki(header_measured_uki, parsed.measured_uki_blake3.as_deref()) {
                Ok(measured) => measured,
                Err(()) => {
                    let denial = molten_vault_core::UkiAttestationDenial::MeasurementConflict {
                        machine: String::from(effective_machine),
                    };
                    self.store.record_uki_attestation_denial(
                        Some(id),
                        effective_machine,
                        Some(parsed.unit.as_str()),
                        denial.reason_code(),
                        now_ms,
                    );
                    return crate::VaultResponse::error(403, "secret_uki_attestation_denied", denial.to_string());
                }
            };

        if let Err(denial) = self.uki_policy.verify(effective_machine, effective_uki) {
            self.store.record_uki_attestation_denial(
                Some(id),
                effective_machine,
                Some(parsed.unit.as_str()),
                denial.reason_code(),
                now_ms,
            );
            return crate::VaultResponse::error(403, "secret_uki_attestation_denied", denial.to_string());
        }

        match self.store.authorize_and_open(
            &id,
            effective_machine,
            &parsed.unit,
            parsed.capability_token.as_deref(),
            now_ms,
        ) {
            Ok((authorized, plaintext)) => {
                let mut plaintext_b64 = base64::engine::general_purpose::STANDARD.encode(plaintext.as_bytes());
                drop(plaintext);
                let resp = crate::VaultResponse::ok(serde_json::json!({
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
            Err(err) => crate::VaultResponse::from_secret_error(&err),
        }
    }
}

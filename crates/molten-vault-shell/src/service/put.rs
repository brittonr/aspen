//! Put and rotate secret request handlers for [`super::VaultAuthorityService`].

use super::VaultAuthorityService;
use super::wire::PutSecretBody;
use super::wire::decode_plaintext_b64;

impl VaultAuthorityService {
    /// Handle `POST /v1/secrets/put` (`is_rotate_only == false`) or `POST /v1/secrets/rotate`
    /// (`is_rotate_only == true`).
    #[must_use]
    pub fn handle_put(
        &self,
        body: &[u8],
        actor: Option<&str>,
        is_rotate_only: bool,
        now_ms: u64,
    ) -> crate::VaultResponse {
        let mut parsed: PutSecretBody = match serde_json::from_slice(body) {
            Ok(parsed) => parsed,
            Err(err) => {
                return crate::VaultResponse::error(
                    400,
                    "secret_bad_request",
                    format!("invalid secret put body: {err}"),
                );
            }
        };
        let id = match parsed.id.into_secret_id() {
            Ok(id) => id,
            Err(err) => return crate::VaultResponse::from_secret_error(&err),
        };
        if let Err(resp) = self.ensure_rotate_target(&id, is_rotate_only) {
            return resp;
        }
        let acl = match self.resolve_put_acl(&id, parsed.acl) {
            Ok(acl) => acl,
            Err(resp) => return resp,
        };
        let next_version = match self.store.next_version(&id) {
            Ok(ver) => ver,
            Err(err) => return crate::VaultResponse::error(500, "secret_store", err),
        };
        let envelope = match self.build_envelope_for_put(
            &id,
            next_version,
            parsed.plaintext_b64.take(),
            parsed.envelope.take(),
            now_ms,
        ) {
            Ok(env) => env,
            Err(resp) => return resp,
        };

        let effective_actor = actor.unwrap_or(self.default_actor.as_str());
        match self.store.put_or_rotate(molten_vault_core::PutSecretInput {
            id,
            envelope,
            acl,
            actor: effective_actor,
            now_ms,
        }) {
            Ok(notification) => crate::VaultResponse::ok(serde_json::json!({
                "id": notification.id,
                "id_canonical": notification.id.canonical_string(),
                "version": notification.version,
                "ciphertext_blake3": notification.ciphertext_blake3,
                "commitment": format!("blake3:{}", notification.ciphertext_blake3),
                "affected_machines": notification.affected_machines,
                "affected_units": notification.affected_units,
                "updated_by": notification.updated_by,
                "updated_ms": notification.updated_ms,
            })),
            Err(err) => crate::VaultResponse::from_secret_error(&err),
        }
    }

    fn ensure_rotate_target(
        &self,
        id: &molten_vault_core::SecretId,
        is_rotate_only: bool,
    ) -> core::result::Result<(), crate::VaultResponse> {
        if !is_rotate_only {
            return Ok(());
        }
        match self.store.contains_secret(id) {
            Ok(true) => Ok(()),
            Ok(false) => Err(crate::VaultResponse::error(
                404,
                "secret_not_found",
                format!("cannot rotate non-existent secret `{}`", id.canonical_string()),
            )),
            Err(err) => Err(crate::VaultResponse::error(500, "secret_store", err)),
        }
    }

    fn resolve_put_acl(
        &self,
        id: &molten_vault_core::SecretId,
        provided: Option<molten_vault_core::SecretAcl>,
    ) -> core::result::Result<molten_vault_core::SecretAcl, crate::VaultResponse> {
        match provided {
            Some(acl) => {
                acl.validate(&id.scope).map_err(|err| crate::VaultResponse::from_secret_error(&err))?;
                Ok(acl)
            }
            None => match self.store.current_acl(id) {
                Ok(Some(existing)) => Ok(existing),
                Ok(None) => Err(crate::VaultResponse::error(
                    400,
                    "secret_validation",
                    "acl is required when creating a new secret",
                )),
                Err(err) => Err(crate::VaultResponse::error(500, "secret_store", err)),
            },
        }
    }

    fn build_envelope_for_put(
        &self,
        id: &molten_vault_core::SecretId,
        next_version: u64,
        plaintext_b64: Option<String>,
        envelope: Option<molten_vault_core::EnvelopeCiphertext>,
        now_ms: u64,
    ) -> core::result::Result<molten_vault_core::EnvelopeCiphertext, crate::VaultResponse> {
        match (plaintext_b64, envelope) {
            (Some(mut b64), None) => {
                let decoded = decode_plaintext_b64(&b64);
                zeroize::Zeroize::zeroize(&mut b64);
                let plaintext = decoded?;
                let sealed = self
                    .store
                    .seal_for_put(id, next_version, plaintext.as_bytes(), now_ms)
                    .map_err(|err| crate::VaultResponse::from_secret_error(&err));
                drop(plaintext);
                sealed
            }
            (None, Some(envelope)) => {
                envelope.validate(id).map_err(|err| crate::VaultResponse::from_secret_error(&err))?;
                if envelope.version != next_version {
                    return Err(crate::VaultResponse::from_secret_error(
                        &molten_vault_core::SecretError::VersionMismatch {
                            expected: next_version,
                            provided: envelope.version,
                        },
                    ));
                }
                Ok(envelope)
            }
            (Some(mut b64), Some(_)) => {
                zeroize::Zeroize::zeroize(&mut b64);
                Err(crate::VaultResponse::error(
                    400,
                    "secret_validation",
                    "provide either `plaintext_b64` or `envelope`, not both",
                ))
            }
            (None, None) => Err(crate::VaultResponse::error(
                400,
                "secret_validation",
                "one of `plaintext_b64` or `envelope` is required",
            )),
        }
    }
}

//! Protocol-agnostic request dispatcher for the native Aspen Vault Authority.

use base64::Engine;

const DEFAULT_AUDIT_LIMIT: u64 = 100;

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum SecretIdWire {
    Canonical(String),
    Structured(molten_vault_core::SecretId),
}

impl SecretIdWire {
    fn into_secret_id(self) -> core::result::Result<molten_vault_core::SecretId, molten_vault_core::SecretError> {
        match self {
            Self::Canonical(raw) => molten_vault_core::SecretId::parse(&raw),
            Self::Structured(id) => {
                id.validate()?;
                Ok(id)
            }
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PutSecretBody {
    id: SecretIdWire,
    plaintext_b64: Option<String>,
    envelope: Option<molten_vault_core::EnvelopeCiphertext>,
    acl: Option<molten_vault_core::SecretAcl>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FetchSecretBody {
    id: SecretIdWire,
    unit: String,
    machine: Option<String>,
    capability_token: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RevokeMachineBody {
    machine: String,
    reason: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RestoreMachineBody {
    machine: String,
}

/// Core Aspen Vault Authority request handler shared between HTTP (`/v1/secrets/*`) and Iroh ALPN
/// `/onix/secrets/1`.
#[derive(Clone)]
#[derive(Debug)]
pub struct VaultAuthorityService {
    store: std::sync::Arc<crate::vault_authority::store::VaultStore>,
    default_actor: String,
}

impl VaultAuthorityService {
    /// Wrap a durable [`crate::vault_authority::store::VaultStore`] into a request-dispatching
    /// authority service.
    #[must_use]
    pub fn new(store: std::sync::Arc<crate::vault_authority::store::VaultStore>) -> Self {
        Self {
            store,
            default_actor: String::from("aspen-vault-operator"),
        }
    }

    /// Borrow the underlying durable store.
    #[must_use]
    pub fn store(&self) -> &crate::vault_authority::store::VaultStore {
        &self.store
    }

    /// Handle `POST /v1/secrets/put` (`is_rotate_only == false`) or `POST /v1/secrets/rotate`
    /// (`is_rotate_only == true`).
    #[must_use]
    pub fn handle_put(
        &self,
        body: &[u8],
        actor: Option<&str>,
        is_rotate_only: bool,
        now_ms: u64,
    ) -> crate::vault_authority::VaultResponse {
        let mut parsed: PutSecretBody = match serde_json::from_slice(body) {
            Ok(parsed) => parsed,
            Err(err) => {
                return crate::vault_authority::VaultResponse::error(
                    400,
                    "secret_bad_request",
                    format!("invalid secret put body: {err}"),
                );
            }
        };
        let id = match parsed.id.into_secret_id() {
            Ok(id) => id,
            Err(err) => return crate::vault_authority::VaultResponse::from_secret_error(&err),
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
            Err(err) => return crate::vault_authority::VaultResponse::error(500, "secret_store", err),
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
            Ok(notification) => crate::vault_authority::VaultResponse::ok(serde_json::json!({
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
            Err(err) => crate::vault_authority::VaultResponse::from_secret_error(&err),
        }
    }

    /// Handle `POST /v1/secrets/fetch` (HTTP) and direct-LAN Iroh ALPN `/onix/secrets/1`.
    #[must_use]
    pub fn handle_fetch(
        &self,
        body: &[u8],
        verified_machine: Option<&str>,
        now_ms: u64,
    ) -> crate::vault_authority::VaultResponse {
        let parsed: FetchSecretBody = match serde_json::from_slice(body) {
            Ok(parsed) => parsed,
            Err(err) => {
                return crate::vault_authority::VaultResponse::error(
                    400,
                    "secret_bad_request",
                    format!("invalid secret fetch body: {err}"),
                );
            }
        };
        let id = match parsed.id.into_secret_id() {
            Ok(id) => id,
            Err(err) => return crate::vault_authority::VaultResponse::from_secret_error(&err),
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
                return crate::vault_authority::VaultResponse::error(
                    403,
                    "secret_machine_spoof",
                    format!("authenticated peer `{verified}` cannot fetch secrets for `{requested}`"),
                );
            }
            (Some(verified), _) => verified,
            (None, Some(requested)) => requested,
            (None, None) => {
                return crate::vault_authority::VaultResponse::error(
                    400,
                    "secret_validation",
                    "field `machine` is required",
                );
            }
        };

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
                let resp = crate::vault_authority::VaultResponse::ok(serde_json::json!({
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
            Err(err) => crate::vault_authority::VaultResponse::from_secret_error(&err),
        }
    }

    /// Handle `GET /v1/secrets/list` (and `GET /v1/secrets`). Never returns ciphertexts or
    /// plaintext.
    #[must_use]
    pub fn handle_list(&self) -> crate::vault_authority::VaultResponse {
        match self.store.list_metadata() {
            Ok((secrets, revoked_machines, rv)) => crate::vault_authority::VaultResponse::ok(serde_json::json!({
                "rv": rv,
                "secrets": secrets,
                "revoked_machines": revoked_machines,
            })),
            Err(err) => crate::vault_authority::VaultResponse::error(500, "secret_store", err),
        }
    }

    /// Handle `POST /v1/secrets/revoke-machine`.
    #[must_use]
    pub fn handle_revoke_machine(
        &self,
        body: &[u8],
        actor: Option<&str>,
        now_ms: u64,
    ) -> crate::vault_authority::VaultResponse {
        let parsed: RevokeMachineBody = match serde_json::from_slice(body) {
            Ok(parsed) => parsed,
            Err(err) => {
                return crate::vault_authority::VaultResponse::error(
                    400,
                    "secret_bad_request",
                    format!("invalid /v1/secrets/revoke-machine body: {err}"),
                );
            }
        };
        let reason = parsed.reason.as_deref().unwrap_or("operator revoked");
        let effective_actor = actor.unwrap_or(self.default_actor.as_str());
        match self.store.revoke_machine(&parsed.machine, effective_actor, reason, now_ms) {
            Ok(record) => crate::vault_authority::VaultResponse::ok(serde_json::json!({
                "machine": record.machine,
                "revoked": true,
                "actor": record.actor,
                "reason": record.reason,
                "revoked_ms": record.revoked_ms,
            })),
            Err(err) => crate::vault_authority::VaultResponse::from_secret_error(&err),
        }
    }

    /// Handle `POST /v1/secrets/restore-machine`.
    #[must_use]
    pub fn handle_restore_machine(
        &self,
        body: &[u8],
        actor: Option<&str>,
        now_ms: u64,
    ) -> crate::vault_authority::VaultResponse {
        let parsed: RestoreMachineBody = match serde_json::from_slice(body) {
            Ok(parsed) => parsed,
            Err(err) => {
                return crate::vault_authority::VaultResponse::error(
                    400,
                    "secret_bad_request",
                    format!("invalid /v1/secrets/restore-machine body: {err}"),
                );
            }
        };
        let effective_actor = actor.unwrap_or(self.default_actor.as_str());
        match self.store.restore_machine(&parsed.machine, effective_actor, now_ms) {
            Ok(was_revoked) => crate::vault_authority::VaultResponse::ok(serde_json::json!({
                "machine": parsed.machine,
                "restored": true,
                "was_revoked": was_revoked,
            })),
            Err(err) => crate::vault_authority::VaultResponse::from_secret_error(&err),
        }
    }

    /// Handle `GET /v1/secrets/audit[?limit=<N>]`.
    #[must_use]
    pub fn handle_audit(&self, query: Option<&str>) -> crate::vault_authority::VaultResponse {
        let limit = match parse_audit_limit(query) {
            Ok(limit) => limit,
            Err(resp) => return resp,
        };
        match self.store.audit_log(limit) {
            Ok(events) => {
                let total = events.len();
                crate::vault_authority::VaultResponse::ok(serde_json::json!({
                    "events": events,
                    "total": total,
                }))
            }
            Err(err) => crate::vault_authority::VaultResponse::error(500, "secret_store", err),
        }
    }

    /// Handle `GET /v1/secrets/health`.
    #[must_use]
    pub fn handle_health(&self) -> crate::vault_authority::VaultResponse {
        match self.store.health_summary() {
            Ok(summary) => crate::vault_authority::VaultResponse::ok(serde_json::json!({
                "status": "ok",
                "authority": "aspen-vault",
                "secret_count": summary.secret_count,
                "revoked_machine_count": summary.revoked_machine_count,
                "audit_count": summary.audit_count,
                "rv": summary.rv,
            })),
            Err(err) => crate::vault_authority::VaultResponse::error(500, "secret_store", err),
        }
    }

    fn ensure_rotate_target(
        &self,
        id: &molten_vault_core::SecretId,
        is_rotate_only: bool,
    ) -> core::result::Result<(), crate::vault_authority::VaultResponse> {
        if !is_rotate_only {
            return Ok(());
        }
        match self.store.contains_secret(id) {
            Ok(true) => Ok(()),
            Ok(false) => Err(crate::vault_authority::VaultResponse::error(
                404,
                "secret_not_found",
                format!("cannot rotate non-existent secret `{}`", id.canonical_string()),
            )),
            Err(err) => Err(crate::vault_authority::VaultResponse::error(500, "secret_store", err)),
        }
    }

    fn resolve_put_acl(
        &self,
        id: &molten_vault_core::SecretId,
        provided: Option<molten_vault_core::SecretAcl>,
    ) -> core::result::Result<molten_vault_core::SecretAcl, crate::vault_authority::VaultResponse> {
        match provided {
            Some(acl) => {
                acl.validate(&id.scope)
                    .map_err(|err| crate::vault_authority::VaultResponse::from_secret_error(&err))?;
                Ok(acl)
            }
            None => match self.store.current_acl(id) {
                Ok(Some(existing)) => Ok(existing),
                Ok(None) => Err(crate::vault_authority::VaultResponse::error(
                    400,
                    "secret_validation",
                    "acl is required when creating a new secret",
                )),
                Err(err) => Err(crate::vault_authority::VaultResponse::error(500, "secret_store", err)),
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
    ) -> core::result::Result<molten_vault_core::EnvelopeCiphertext, crate::vault_authority::VaultResponse> {
        match (plaintext_b64, envelope) {
            (Some(mut b64), None) => {
                let decoded = decode_plaintext_b64(&b64);
                zeroize::Zeroize::zeroize(&mut b64);
                let plaintext = decoded?;
                let sealed = self
                    .store
                    .seal_for_put(id, next_version, plaintext.as_bytes(), now_ms)
                    .map_err(|err| crate::vault_authority::VaultResponse::from_secret_error(&err));
                drop(plaintext);
                sealed
            }
            (None, Some(envelope)) => {
                envelope
                    .validate(id)
                    .map_err(|err| crate::vault_authority::VaultResponse::from_secret_error(&err))?;
                if envelope.version != next_version {
                    return Err(crate::vault_authority::VaultResponse::from_secret_error(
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
                Err(crate::vault_authority::VaultResponse::error(
                    400,
                    "secret_validation",
                    "provide either `plaintext_b64` or `envelope`, not both",
                ))
            }
            (None, None) => Err(crate::vault_authority::VaultResponse::error(
                400,
                "secret_validation",
                "one of `plaintext_b64` or `envelope` is required",
            )),
        }
    }
}

fn decode_plaintext_b64(
    encoded: &str,
) -> core::result::Result<molten_vault_core::SecretPlaintext, crate::vault_authority::VaultResponse> {
    let raw = base64::engine::general_purpose::STANDARD.decode(encoded.as_bytes()).map_err(|err| {
        crate::vault_authority::VaultResponse::error(
            400,
            "secret_invalid_base64",
            format!("plaintext_b64 is not valid base64: {err}"),
        )
    })?;
    Ok(molten_vault_core::SecretPlaintext::new(raw))
}

fn parse_audit_limit(query: Option<&str>) -> core::result::Result<u64, crate::vault_authority::VaultResponse> {
    let Some(raw_query) = query.filter(|q| !q.is_empty()) else {
        return Ok(DEFAULT_AUDIT_LIMIT);
    };
    let mut limit = DEFAULT_AUDIT_LIMIT;
    for pair in raw_query.split('&') {
        let Some((key, value)) = pair.split_once('=') else {
            return Err(crate::vault_authority::VaultResponse::error(
                400,
                "vault_query",
                format!("malformed query parameter `{pair}`"),
            ));
        };
        if key != "limit" {
            return Err(crate::vault_authority::VaultResponse::error(
                400,
                "vault_query",
                format!("unknown query parameter `{key}` on /v1/secrets/audit"),
            ));
        }
        let parsed = value.parse::<u64>().map_err(|_| {
            crate::vault_authority::VaultResponse::error(
                400,
                "vault_query",
                format!("`limit` must be an integer in 1..={}", molten_vault_core::MAX_AUDIT_EVENTS),
            )
        })?;
        if parsed == 0 || parsed > molten_vault_core::MAX_AUDIT_EVENTS {
            return Err(crate::vault_authority::VaultResponse::error(
                400,
                "vault_query",
                format!("`limit` must be an integer in 1..={}", molten_vault_core::MAX_AUDIT_EVENTS),
            ));
        }
        limit = parsed;
    }
    Ok(limit)
}

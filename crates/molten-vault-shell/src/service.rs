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

/// Wire-compatible JSON request body for `POST /v1/secrets/fetch` and Iroh ALPN
/// `/onix/secrets/1`.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VaultFetchRequest {
    pub id: String,
    pub unit: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capability_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub measured_uki_blake3: Option<String>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lease_id: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FetchSecretBody {
    id: SecretIdWire,
    unit: String,
    machine: Option<String>,
    capability_token: Option<String>,
    measured_uki_blake3: Option<String>,
    #[serde(default)]
    lease_id: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct LeaseIssueBody {
    id: SecretIdWire,
    machine: String,
    unit: String,
    #[serde(default)]
    ttl_secs: Option<u64>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct LeaseValidateBody {
    lease_id: String,
    id: SecretIdWire,
    machine: String,
    unit: String,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct LeaseRevokeBody {
    lease_id: String,
    #[serde(default)]
    reason: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RotateDueBody {
    #[serde(default)]
    max_age_secs: Option<u64>,
    #[serde(default)]
    rekey_only: bool,
    #[serde(default)]
    dry_run: bool,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ReplicateEntryBody {
    entry: molten_vault_core::VaultLogEntry,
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

/// Core Aspen Vault Authority request handler shared between HTTP (`/v1/secrets/*`, `/v1/vault/*`)
/// and Iroh ALPN `/onix/secrets/1` + `/onix/vault/1`.
#[derive(Clone)]
#[derive(Debug)]
pub struct VaultAuthorityService {
    store: std::sync::Arc<crate::store::VaultStore>,
    default_actor: String,
    uki_policy: std::sync::Arc<molten_vault_core::ApprovedUkiPolicy>,
    unseal_config: Option<std::sync::Arc<crate::replication::UnsealPeerConfig>>,
    replication_tx: Option<tokio::sync::mpsc::UnboundedSender<molten_vault_core::VaultLogEntry>>,
}

impl VaultAuthorityService {
    /// Wrap a durable [`crate::store::VaultStore`] into a request-dispatching
    /// authority service.
    #[must_use]
    pub fn new(store: std::sync::Arc<crate::store::VaultStore>) -> Self {
        Self {
            store,
            default_actor: String::from("aspen-vault-operator"),
            uki_policy: std::sync::Arc::new(molten_vault_core::ApprovedUkiPolicy::new(false)),
            unseal_config: None,
            replication_tx: None,
        }
    }

    /// Attach a validated measured-UKI attestation policy to this authority service.
    #[must_use]
    pub fn with_uki_policy(mut self, uki_policy: molten_vault_core::ApprovedUkiPolicy) -> Self {
        self.uki_policy = std::sync::Arc::new(uki_policy);
        self
    }

    /// Attach a peer Shamir unseal share server configuration (gated by machine allowlist +
    /// UKI/generation policy + signed reveal receipts).
    #[must_use]
    pub fn with_unseal_config(mut self, config: crate::replication::UnsealPeerConfig) -> Self {
        self.unseal_config = Some(std::sync::Arc::new(config));
        self
    }

    /// Attach a replication broadcast channel so every locally committed mutation is forwarded to
    /// configured cluster peers.
    #[must_use]
    pub fn with_replication_sender(
        mut self,
        tx: tokio::sync::mpsc::UnboundedSender<molten_vault_core::VaultLogEntry>,
    ) -> Self {
        self.replication_tx = Some(tx);
        self
    }

    fn publish_replicated_entry(&self, entry: molten_vault_core::VaultLogEntry) {
        if let Some(ref tx) = self.replication_tx {
            let _ = tx.send(entry);
        }
    }

    /// Borrow the active measured-UKI attestation policy.
    #[must_use]
    pub fn uki_policy(&self) -> &molten_vault_core::ApprovedUkiPolicy {
        &self.uki_policy
    }

    /// Borrow the underlying durable store.
    #[must_use]
    pub fn store(&self) -> &crate::store::VaultStore {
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
        match self.store.put_or_rotate_with_entry(molten_vault_core::PutSecretInput {
            id,
            envelope,
            acl,
            actor: effective_actor,
            now_ms,
        }) {
            Ok((notification, entry)) => {
                let log_index = entry.index;
                let catalog_root_blake3 = entry.catalog_root.clone();
                self.publish_replicated_entry(entry);
                crate::VaultResponse::ok(serde_json::json!({
                    "id": notification.id,
                    "id_canonical": notification.id.canonical_string(),
                    "version": notification.version,
                    "ciphertext_blake3": notification.ciphertext_blake3,
                    "commitment": format!("blake3:{}", notification.ciphertext_blake3),
                    "affected_machines": notification.affected_machines,
                    "affected_units": notification.affected_units,
                    "updated_by": notification.updated_by,
                    "updated_ms": notification.updated_ms,
                    "log_index": log_index,
                    "catalog_root_blake3": catalog_root_blake3,
                }))
            }
            Err(err) => crate::VaultResponse::from_secret_error(&err),
        }
    }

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
        let parsed: FetchSecretBody = match serde_json::from_slice(body) {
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

        let effective_uki = match reconcile_measured_uki(header_measured_uki, parsed.measured_uki_blake3.as_deref()) {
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

        match self.store.authorize_and_open_with_lease(
            &id,
            effective_machine,
            &parsed.unit,
            parsed.capability_token.as_deref(),
            parsed.lease_id.as_deref(),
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

    /// Handle `GET /v1/secrets/list` (and `GET /v1/secrets`). Never returns ciphertexts or
    /// plaintext.
    #[must_use]
    pub fn handle_list(&self) -> crate::VaultResponse {
        match self.store.list_metadata() {
            Ok((secrets, revoked_machines, rv)) => crate::VaultResponse::ok(serde_json::json!({
                "rv": rv,
                "secrets": secrets,
                "revoked_machines": revoked_machines,
            })),
            Err(err) => crate::VaultResponse::error(500, "secret_store", err),
        }
    }

    /// Handle `POST /v1/secrets/revoke-machine`.
    #[must_use]
    pub fn handle_revoke_machine(&self, body: &[u8], actor: Option<&str>, now_ms: u64) -> crate::VaultResponse {
        let parsed: RevokeMachineBody = match serde_json::from_slice(body) {
            Ok(parsed) => parsed,
            Err(err) => {
                return crate::VaultResponse::error(
                    400,
                    "secret_bad_request",
                    format!("invalid /v1/secrets/revoke-machine body: {err}"),
                );
            }
        };
        let reason = parsed.reason.as_deref().unwrap_or("operator revoked");
        let effective_actor = actor.unwrap_or(self.default_actor.as_str());
        match self.store.revoke_machine_with_entry(&parsed.machine, effective_actor, reason, now_ms) {
            Ok((record, entry)) => {
                let log_index = entry.index;
                let catalog_root_blake3 = entry.catalog_root.clone();
                self.publish_replicated_entry(entry);
                crate::VaultResponse::ok(serde_json::json!({
                    "machine": record.machine,
                    "revoked": true,
                    "actor": record.actor,
                    "reason": record.reason,
                    "revoked_ms": record.revoked_ms,
                    "log_index": log_index,
                    "catalog_root_blake3": catalog_root_blake3,
                }))
            }
            Err(err) => crate::VaultResponse::from_secret_error(&err),
        }
    }

    /// Handle `POST /v1/secrets/restore-machine`.
    #[must_use]
    pub fn handle_restore_machine(&self, body: &[u8], actor: Option<&str>, now_ms: u64) -> crate::VaultResponse {
        let parsed: RestoreMachineBody = match serde_json::from_slice(body) {
            Ok(parsed) => parsed,
            Err(err) => {
                return crate::VaultResponse::error(
                    400,
                    "secret_bad_request",
                    format!("invalid /v1/secrets/restore-machine body: {err}"),
                );
            }
        };
        let effective_actor = actor.unwrap_or(self.default_actor.as_str());
        match self.store.restore_machine_with_entry(&parsed.machine, effective_actor, now_ms) {
            Ok((was_revoked, entry)) => {
                let log_index = entry.index;
                let catalog_root_blake3 = entry.catalog_root.clone();
                self.publish_replicated_entry(entry);
                crate::VaultResponse::ok(serde_json::json!({
                    "machine": parsed.machine,
                    "restored": true,
                    "was_revoked": was_revoked,
                    "log_index": log_index,
                    "catalog_root_blake3": catalog_root_blake3,
                }))
            }
            Err(err) => crate::VaultResponse::from_secret_error(&err),
        }
    }

    /// Handle `GET /v1/secrets/audit[?limit=<N>]`.
    #[must_use]
    pub fn handle_audit(&self, query: Option<&str>) -> crate::VaultResponse {
        let limit = match parse_audit_limit(query) {
            Ok(limit) => limit,
            Err(resp) => return resp,
        };
        match self.store.audit_log(limit) {
            Ok(events) => {
                let total = events.len();
                crate::VaultResponse::ok(serde_json::json!({
                    "events": events,
                    "total": total,
                }))
            }
            Err(err) => crate::VaultResponse::error(500, "secret_store", err),
        }
    }

    /// Handle `GET /v1/secrets/health`.
    #[must_use]
    pub fn handle_health(&self) -> crate::VaultResponse {
        match self.store.health_summary() {
            Ok(summary) => crate::VaultResponse::ok(serde_json::json!({
                "status": "ok",
                "authority": "aspen-vault",
                "secret_count": summary.secret_count,
                "revoked_machine_count": summary.revoked_machine_count,
                "audit_count": summary.audit_count,
                "rv": summary.rv,
                "catalog_root_blake3": summary.catalog_root_blake3,
                "current_term": summary.current_term,
                "last_applied_index": summary.last_applied_index,
                "active_lease_count": summary.active_lease_count,
                "uki_attestation_required": self.uki_policy.require_uki_attestation,
                "uki_policy_machine_count": self.uki_policy.machines.len(),
                "unseal_share_enabled": self.unseal_config.is_some(),
            })),
            Err(err) => crate::VaultResponse::error(500, "secret_store", err),
        }
    }

    /// Handle `GET /v1/vault/status` and Iroh `/onix/vault/1` `status` RPC.
    #[must_use]
    pub fn handle_vault_status(&self) -> crate::VaultResponse {
        match self.store.replication_status() {
            Ok(status) => match serde_json::to_value(&status) {
                Ok(val) => crate::VaultResponse::ok(val),
                Err(err) => crate::VaultResponse::error(500, "vault_encode", err.to_string()),
            },
            Err(err) => crate::VaultResponse::error(500, "secret_store", err),
        }
    }

    /// Handle `POST /v1/vault/sync` and Iroh `/onix/vault/1` `sync` RPC.
    #[must_use]
    pub fn handle_sync(&self, body: &[u8]) -> crate::VaultResponse {
        let parsed: crate::replication::VaultSyncRequest = match serde_json::from_slice(body) {
            Ok(parsed) => parsed,
            Err(err) => {
                return crate::VaultResponse::error(
                    400,
                    "vault_bad_request",
                    format!("invalid /v1/vault/sync body: {err}"),
                );
            }
        };
        match self.store.build_peer_delta(parsed.last_applied_index, parsed.catalog_root_blake3.as_deref()) {
            Ok(delta) => match serde_json::to_value(&delta) {
                Ok(val) => crate::VaultResponse::ok(val),
                Err(err) => crate::VaultResponse::error(500, "vault_encode", err.to_string()),
            },
            Err(err) => crate::VaultResponse::error(500, "secret_store", err),
        }
    }

    /// Handle `POST /v1/vault/replicate` and Iroh `/onix/vault/1` `replicate_entry` RPC.
    #[must_use]
    pub fn handle_replicate_entry(&self, body: &[u8]) -> crate::VaultResponse {
        let parsed: ReplicateEntryBody = match serde_json::from_slice(body) {
            Ok(parsed) => parsed,
            Err(err) => {
                return crate::VaultResponse::error(
                    400,
                    "vault_bad_request",
                    format!("invalid /v1/vault/replicate body: {err}"),
                );
            }
        };
        match self.store.apply_replicated_entry(&parsed.entry) {
            Ok(()) => match self.store.replication_status() {
                Ok(status) => crate::VaultResponse::ok(serde_json::json!({
                    "applied": true,
                    "last_applied_index": status.last_applied_index,
                    "current_term": status.current_term,
                    "catalog_root_blake3": status.catalog_root_blake3,
                })),
                Err(err) => crate::VaultResponse::error(500, "secret_store", err),
            },
            Err(err) => crate::VaultResponse::from_secret_error(&err),
        }
    }

    /// Handle `POST /v1/vault/unseal-share` and Iroh `/onix/vault/1` `unseal_share` RPC.
    ///
    /// Strictly gated by:
    /// 1. Local Shamir share configured.
    /// 2. Verified transport identity (no spoofing) + explicit machine allowlist.
    /// 3. Machine not revoked in catalog.
    /// 4. Measured UKI attestation policy + optional boot generation policy.
    /// 5. Commitment match check + signed [`molten_vault_core::VaultRevealReceipt`] audit logging.
    #[must_use]
    pub fn handle_unseal_share(
        &self,
        body: &[u8],
        verified_machine: Option<&str>,
        header_measured_uki: Option<&str>,
        now_ms: u64,
    ) -> crate::VaultResponse {
        let Some(ref config) = self.unseal_config else {
            return crate::VaultResponse::error(
                404,
                "vault_unseal_share_unconfigured",
                "peer unseal share serving is not configured on this node",
            );
        };
        let parsed: crate::replication::UnsealShareRequest = match serde_json::from_slice(body) {
            Ok(parsed) => parsed,
            Err(err) => {
                return crate::VaultResponse::error(
                    400,
                    "vault_bad_request",
                    format!("invalid /v1/vault/unseal-share body: {err}"),
                );
            }
        };
        if let Err(err) = molten_vault_core::validate_slug("requester_machine", &parsed.requester_machine) {
            return crate::VaultResponse::from_secret_error(&err);
        }

        let effective_machine = match verified_machine {
            Some(verified) if verified != parsed.requester_machine => {
                let _ = self.store.record_unseal_share_decision(verified, false, Some("unseal_machine_spoof"), now_ms);
                return crate::VaultResponse::error(
                    403,
                    "vault_unseal_machine_spoof",
                    format!(
                        "authenticated peer `{verified}` cannot request unseal share for `{}`",
                        parsed.requester_machine
                    ),
                );
            }
            Some(verified) => verified,
            None => parsed.requester_machine.as_str(),
        };

        if !config.allowed_machines.contains(effective_machine) {
            let _ = self.store.record_unseal_share_decision(
                effective_machine,
                false,
                Some("unseal_machine_not_allowlisted"),
                now_ms,
            );
            return crate::VaultResponse::error(
                403,
                "vault_unseal_unauthorized",
                format!("machine `{effective_machine}` is not in the peer unseal allowlist"),
            );
        }

        match self.store.is_machine_revoked(effective_machine) {
            Ok(true) => {
                let _ =
                    self.store.record_unseal_share_decision(effective_machine, false, Some("machine_revoked"), now_ms);
                return crate::VaultResponse::error(
                    403,
                    "secret_machine_revoked",
                    format!("machine `{effective_machine}` is revoked"),
                );
            }
            Ok(false) => {}
            Err(err) => return crate::VaultResponse::error(500, "secret_store", err),
        }

        let effective_uki = match reconcile_measured_uki(header_measured_uki, parsed.measured_uki_blake3.as_deref()) {
            Ok(measured) => measured,
            Err(()) => {
                let denial = molten_vault_core::UkiAttestationDenial::MeasurementConflict {
                    machine: String::from(effective_machine),
                };
                self.store.record_uki_attestation_denial(
                    None,
                    effective_machine,
                    Some("aspen-vault.service"),
                    denial.reason_code(),
                    now_ms,
                );
                let _ = self.store.record_unseal_share_decision(
                    effective_machine,
                    false,
                    Some(denial.reason_code()),
                    now_ms,
                );
                return crate::VaultResponse::error(403, "secret_uki_attestation_denied", denial.to_string());
            }
        };

        if let Err(denial) = self.uki_policy.verify(effective_machine, effective_uki) {
            self.store.record_uki_attestation_denial(
                None,
                effective_machine,
                Some("aspen-vault.service"),
                denial.reason_code(),
                now_ms,
            );
            let _ =
                self.store
                    .record_unseal_share_decision(effective_machine, false, Some(denial.reason_code()), now_ms);
            return crate::VaultResponse::error(403, "secret_uki_attestation_denied", denial.to_string());
        }

        if let Err((code, message)) = config.verify_generation(effective_machine, parsed.generation) {
            let _ = self.store.record_unseal_share_decision(effective_machine, false, Some(code), now_ms);
            return crate::VaultResponse::error(403, "vault_generation_denied", message);
        }

        let local_commitment = config.local_share.commitment_hex();
        if let Some(ref expected) = parsed.expected_commitment_blake3
            && expected != &local_commitment
        {
            let _ =
                self.store
                    .record_unseal_share_decision(effective_machine, false, Some("commitment_mismatch"), now_ms);
            return crate::VaultResponse::error(
                409,
                "vault_commitment_mismatch",
                "requested KEK share commitment does not match this node's share",
            );
        }

        let reveal_receipt = match self.store.record_unseal_share_decision(effective_machine, true, None, now_ms) {
            Ok(receipt) => receipt,
            Err(err) => return crate::VaultResponse::error(500, "secret_store", err),
        };
        let provider_node = self.store.replication_status().map_or_else(|_| String::from("local-vault"), |s| s.node_id);

        let reply = crate::replication::UnsealShareReply {
            share: config.local_share.clone(),
            provider_node,
            commitment_blake3: local_commitment,
            reveal_receipt,
            status: None,
        };
        match serde_json::to_value(&reply) {
            Ok(val) => crate::VaultResponse::ok(val),
            Err(err) => crate::VaultResponse::error(500, "vault_encode", err.to_string()),
        }
    }

    /// Handle `POST /v1/secrets/lease-issue`.
    #[must_use]
    pub fn handle_lease_issue(&self, body: &[u8], actor: Option<&str>, now_ms: u64) -> crate::VaultResponse {
        let parsed: LeaseIssueBody = match serde_json::from_slice(body) {
            Ok(parsed) => parsed,
            Err(err) => {
                return crate::VaultResponse::error(
                    400,
                    "secret_bad_request",
                    format!("invalid /v1/secrets/lease-issue body: {err}"),
                );
            }
        };
        let id = match parsed.id.into_secret_id() {
            Ok(id) => id,
            Err(err) => return crate::VaultResponse::from_secret_error(&err),
        };
        let effective_actor = actor.unwrap_or(self.default_actor.as_str());
        match self.store.issue_lease(&molten_vault_core::IssueLeaseInput {
            id: &id,
            machine: &parsed.machine,
            unit: &parsed.unit,
            requested_ttl_secs: parsed.ttl_secs,
            actor: effective_actor,
            now_ms,
        }) {
            Ok((lease, entry)) => {
                let log_index = entry.index;
                let catalog_root_blake3 = entry.catalog_root.clone();
                self.publish_replicated_entry(entry);
                crate::VaultResponse::ok(serde_json::json!({
                    "lease": lease,
                    "log_index": log_index,
                    "catalog_root_blake3": catalog_root_blake3,
                }))
            }
            Err(err) => crate::VaultResponse::from_secret_error(&err),
        }
    }

    /// Handle `POST /v1/secrets/lease-validate`.
    #[must_use]
    pub fn handle_lease_validate(&self, body: &[u8], now_ms: u64) -> crate::VaultResponse {
        let parsed: LeaseValidateBody = match serde_json::from_slice(body) {
            Ok(parsed) => parsed,
            Err(err) => {
                return crate::VaultResponse::error(
                    400,
                    "secret_bad_request",
                    format!("invalid /v1/secrets/lease-validate body: {err}"),
                );
            }
        };
        let id = match parsed.id.into_secret_id() {
            Ok(id) => id,
            Err(err) => return crate::VaultResponse::from_secret_error(&err),
        };
        match self.store.validate_lease(&parsed.lease_id, &parsed.machine, &parsed.unit, &id, now_ms) {
            Ok(lease) => crate::VaultResponse::ok(serde_json::json!({
                "valid": true,
                "lease": lease,
            })),
            Err(err) => crate::VaultResponse::from_secret_error(&err),
        }
    }

    /// Handle `POST /v1/secrets/lease-revoke`.
    #[must_use]
    pub fn handle_lease_revoke(&self, body: &[u8], actor: Option<&str>, now_ms: u64) -> crate::VaultResponse {
        let parsed: LeaseRevokeBody = match serde_json::from_slice(body) {
            Ok(parsed) => parsed,
            Err(err) => {
                return crate::VaultResponse::error(
                    400,
                    "secret_bad_request",
                    format!("invalid /v1/secrets/lease-revoke body: {err}"),
                );
            }
        };
        let effective_actor = actor.unwrap_or(self.default_actor.as_str());
        let reason = parsed.reason.as_deref().unwrap_or("operator revoked lease");
        match self.store.revoke_lease(&parsed.lease_id, effective_actor, reason, now_ms) {
            Ok((lease, entry)) => {
                let log_index = entry.index;
                let catalog_root_blake3 = entry.catalog_root.clone();
                self.publish_replicated_entry(entry);
                crate::VaultResponse::ok(serde_json::json!({
                    "revoked": true,
                    "lease": lease,
                    "log_index": log_index,
                    "catalog_root_blake3": catalog_root_blake3,
                }))
            }
            Err(err) => crate::VaultResponse::from_secret_error(&err),
        }
    }

    /// Handle `POST /v1/secrets/rotate-due`.
    #[must_use]
    pub fn handle_rotate_due(&self, body: &[u8], actor: Option<&str>, now_ms: u64) -> crate::VaultResponse {
        let parsed: RotateDueBody = if body.is_empty() {
            RotateDueBody {
                max_age_secs: None,
                rekey_only: false,
                dry_run: false,
            }
        } else {
            match serde_json::from_slice(body) {
                Ok(parsed) => parsed,
                Err(err) => {
                    return crate::VaultResponse::error(
                        400,
                        "secret_bad_request",
                        format!("invalid /v1/secrets/rotate-due body: {err}"),
                    );
                }
            }
        };
        if parsed.dry_run {
            return match self.store.secrets_due_for_rotation(parsed.max_age_secs, now_ms) {
                Ok(due) => {
                    let catalog_root_blake3 =
                        self.store.replication_status().map_or_else(|_| String::new(), |s| s.catalog_root_blake3);
                    crate::VaultResponse::ok(serde_json::json!({
                        "dry_run": true,
                        "due_count": due.len(),
                        "rotated_count": 0,
                        "due": due,
                        "rotated": [],
                        "catalog_root_blake3": catalog_root_blake3,
                    }))
                }
                Err(err) => crate::VaultResponse::error(500, "secret_store", err),
            };
        }
        let effective_actor = actor.unwrap_or(self.default_actor.as_str());
        match self.store.rotate_due_secrets(parsed.max_age_secs, parsed.rekey_only, effective_actor, now_ms) {
            Ok((rotated, entries)) => {
                let catalog_root_blake3 = entries.last().map_or_else(
                    || self.store.replication_status().map_or_else(|_| String::new(), |s| s.catalog_root_blake3),
                    |e| e.catalog_root.clone(),
                );
                for entry in entries {
                    self.publish_replicated_entry(entry);
                }
                crate::VaultResponse::ok(serde_json::json!({
                    "dry_run": false,
                    "due_count": rotated.len(),
                    "rotated_count": rotated.len(),
                    "rotated": rotated,
                    "catalog_root_blake3": catalog_root_blake3,
                }))
            }
            Err(err) => crate::VaultResponse::from_secret_error(&err),
        }
    }

    /// Handle `GET /v1/secrets/receipts[?limit=<N>]`.
    #[must_use]
    pub fn handle_reveal_receipts(&self, query: Option<&str>) -> crate::VaultResponse {
        let limit = match parse_audit_limit(query) {
            Ok(limit) => limit,
            Err(resp) => return resp,
        };
        match self.store.reveal_receipts(limit) {
            Ok(receipts) => {
                let total = receipts.len();
                crate::VaultResponse::ok(serde_json::json!({
                    "receipts": receipts,
                    "total": total,
                }))
            }
            Err(err) => crate::VaultResponse::error(500, "secret_store", err),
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

fn reconcile_measured_uki<'a>(
    header_uki: Option<&'a str>,
    body_uki: Option<&'a str>,
) -> core::result::Result<Option<&'a str>, ()> {
    let hdr = header_uki.map(str::trim).filter(|s| !s.is_empty());
    let body = body_uki.map(str::trim).filter(|s| !s.is_empty());
    match (hdr, body) {
        (Some(h), Some(b)) => {
            if h == b {
                Ok(Some(h))
            } else {
                Err(())
            }
        }
        (Some(h), None) => Ok(Some(h)),
        (None, Some(b)) => Ok(Some(b)),
        (None, None) => Ok(None),
    }
}

fn decode_plaintext_b64(
    encoded: &str,
) -> core::result::Result<molten_vault_core::SecretPlaintext, crate::VaultResponse> {
    let raw = base64::engine::general_purpose::STANDARD.decode(encoded.as_bytes()).map_err(|err| {
        crate::VaultResponse::error(400, "secret_invalid_base64", format!("plaintext_b64 is not valid base64: {err}"))
    })?;
    Ok(molten_vault_core::SecretPlaintext::new(raw))
}

fn parse_audit_limit(query: Option<&str>) -> core::result::Result<u64, crate::VaultResponse> {
    let Some(raw_query) = query.filter(|q| !q.is_empty()) else {
        return Ok(DEFAULT_AUDIT_LIMIT);
    };
    let mut limit = DEFAULT_AUDIT_LIMIT;
    for pair in raw_query.split('&') {
        let Some((key, value)) = pair.split_once('=') else {
            return Err(crate::VaultResponse::error(400, "vault_query", format!("malformed query parameter `{pair}`")));
        };
        if key != "limit" {
            return Err(crate::VaultResponse::error(
                400,
                "vault_query",
                format!("unknown query parameter `{key}` on /v1/secrets/audit"),
            ));
        }
        let parsed = value.parse::<u64>().map_err(|_| {
            crate::VaultResponse::error(
                400,
                "vault_query",
                format!("`limit` must be an integer in 1..={}", molten_vault_core::MAX_AUDIT_EVENTS),
            )
        })?;
        if parsed == 0 || parsed > molten_vault_core::MAX_AUDIT_EVENTS {
            return Err(crate::VaultResponse::error(
                400,
                "vault_query",
                format!("`limit` must be an integer in 1..={}", molten_vault_core::MAX_AUDIT_EVENTS),
            ));
        }
        limit = parsed;
    }
    Ok(limit)
}

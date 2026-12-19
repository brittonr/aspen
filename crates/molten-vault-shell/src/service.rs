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
    replica_peers: std::sync::Arc<std::collections::BTreeMap<String, Option<::iroh::PublicKey>>>,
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
            replica_peers: std::sync::Arc::new(std::collections::BTreeMap::new()),
            replication_tx: None,
        }
    }

    /// Attach a validated measured-UKI attestation policy to this authority service.
    #[must_use]
    pub fn with_uki_policy(mut self, uki_policy: molten_vault_core::ApprovedUkiPolicy) -> Self {
        self.uki_policy = std::sync::Arc::new(uki_policy);
        self
    }

    /// Attach a peer Shamir unseal share server configuration (Iroh-only, gated by transport
    /// identity + allowlist + revocation + optional Ed25519-signed boot attestation).
    #[must_use]
    pub fn with_unseal_config(mut self, config: crate::replication::UnsealPeerConfig) -> Self {
        self.unseal_config = Some(std::sync::Arc::new(config));
        self
    }

    /// Register the pinned set of authorized vault replica nodes (strictly separate from the
    /// general client `VaultPeerMap`). Only nodes in this set may replicate entries, sync deltas,
    /// or inspect replication status.
    #[must_use]
    pub fn with_replica_peers(mut self, peers: std::collections::BTreeMap<String, Option<::iroh::PublicKey>>) -> Self {
        self.replica_peers = std::sync::Arc::new(peers);
        self
    }

    /// Populate the pinned authorized replica set directly from configured
    /// [`crate::VaultPeerEndpoint`] entries (pinning each Iroh peer's Ed25519 `PublicKey`).
    #[must_use]
    pub fn with_replica_endpoints(self, endpoints: &[crate::VaultPeerEndpoint]) -> Self {
        let mut map = std::collections::BTreeMap::new();
        for peer in endpoints {
            map.insert(peer.machine().to_owned(), peer.endpoint_id());
        }
        self.with_replica_peers(map)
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

    /// Handle loopback `GET /v1/vault/status` and authenticated Iroh `/onix/vault/1` `status` RPC.
    ///
    /// Gated by the pinned `replica_peers` allowlist over Iroh and loopback-only over HTTP.
    #[must_use]
    pub fn handle_vault_status(&self, verified_machine: Option<&str>, is_loopback_http: bool) -> crate::VaultResponse {
        if let Err(resp) = self.authorize_replica_caller(verified_machine, None, is_loopback_http, false) {
            return resp;
        }
        match self.store.replication_status() {
            Ok(status) => match serde_json::to_value(&status) {
                Ok(val) => crate::VaultResponse::ok(val),
                Err(err) => crate::VaultResponse::error(500, "vault_encode", err.to_string()),
            },
            Err(err) => crate::VaultResponse::error(500, "secret_store", err),
        }
    }

    /// Handle loopback `POST /v1/vault/sync` and authenticated Iroh `/onix/vault/1` `sync` RPC.
    ///
    /// Gated strictly by the pinned `replica_peers` allowlist (separate from client `peer_map`)
    /// over Iroh and loopback-only + replica allowlist over HTTP.
    #[must_use]
    pub fn handle_sync(
        &self,
        body: &[u8],
        verified_machine: Option<&str>,
        is_loopback_http: bool,
    ) -> crate::VaultResponse {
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
        if let Err(resp) =
            self.authorize_replica_caller(verified_machine, parsed.requester_node.as_deref(), is_loopback_http, true)
        {
            return resp;
        }
        match self.store.build_peer_delta(parsed.last_applied_index, parsed.catalog_root_blake3.as_deref()) {
            Ok(delta) => match serde_json::to_value(&delta) {
                Ok(val) => crate::VaultResponse::ok(val),
                Err(err) => crate::VaultResponse::error(500, "vault_encode", err.to_string()),
            },
            Err(err) => crate::VaultResponse::error(500, "secret_store", err),
        }
    }

    /// Handle loopback `POST /v1/vault/replicate` and authenticated Iroh `/onix/vault/1`
    /// `replicate_entry` RPC.
    ///
    /// Verifies:
    /// 1. Transport gating: Iroh peer must be in `replica_peers` AND match `entry.leader_node`;
    ///    HTTP caller must be loopback AND `entry.leader_node` must be in `replica_peers`.
    /// 2. Pinned Ed25519 `verify_strict` leader signature when a public key is pinned for
    ///    `entry.leader_node` (always true for Iroh peers).
    /// 3. `VaultReplicationAuthKey` keyed BLAKE3 MAC, bounded term jump (`<= MAX_TERM_JUMP`),
    ///    monotonic `(term, index)` fencing, and catalog root chain continuity.
    #[must_use]
    pub fn handle_replicate_entry(
        &self,
        body: &[u8],
        verified_machine: Option<&str>,
        is_loopback_http: bool,
    ) -> crate::VaultResponse {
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
        if let Err(resp) = self.authorize_replica_caller(
            verified_machine,
            Some(parsed.entry.leader_node.as_str()),
            is_loopback_http,
            true,
        ) {
            return resp;
        }
        if let Some(verified) = verified_machine
            && verified != parsed.entry.leader_node
        {
            return crate::VaultResponse::error(
                403,
                "vault_replica_leader_spoof",
                format!(
                    "authenticated replica `{verified}` cannot submit entry claiming leader `{}`",
                    parsed.entry.leader_node
                ),
            );
        }
        if let Some(Some(pinned_pubkey)) = self.replica_peers.get(&parsed.entry.leader_node)
            && let Err(err) = crate::replication::verify_entry_ed25519_signature(pinned_pubkey, &parsed.entry)
        {
            return crate::VaultResponse::error(403, "vault_replica_bad_signature", err);
        }

        let allowed_replicas: std::collections::BTreeSet<String> = self.replica_peers.keys().cloned().collect();
        match self.store.apply_replicated_entry(&parsed.entry, &allowed_replicas) {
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

    /// Handle authenticated Iroh `/onix/vault/1` `unseal_share` RPC (NEVER served over plain HTTP).
    ///
    /// Strictly gated by:
    /// 1. Local Shamir share configured.
    /// 2. Mandatory transport-verified Iroh identity (`verified_machine == Some(_)` — fails closed
    ///    when `None`), anti-spoof match against `requester_machine`, and explicit machine
    ///    allowlist.
    /// 3. Machine not revoked in catalog.
    /// 4. Whenever UKI policy or generation policy applies to the machine: mandatory Ed25519-signed
    ///    [`crate::SignedBootAttestation`] verified (`verify_strict`) against the pinned
    ///    `boot_attestation_authority` public key (never trusts self-asserted UKI or generation).
    ///    When neither policy applies, this gate enforces Iroh transport identity + allowlist +
    ///    revocation + commitment check.
    /// 5. Commitment match check + signed [`molten_vault_core::VaultRevealReceipt`] audit logging.
    #[must_use]
    pub fn handle_unseal_share(
        &self,
        body: &[u8],
        verified_machine: Option<&str>,
        now_ms: u64,
    ) -> crate::VaultResponse {
        let Some(ref config) = self.unseal_config else {
            return crate::VaultResponse::error(
                404,
                "vault_unseal_share_unconfigured",
                "peer unseal share serving is not configured on this node",
            );
        };
        let Some(verified) = verified_machine else {
            let _ = self.store.record_unseal_share_decision(
                "unauthenticated-transport",
                false,
                Some("unseal_transport_unauthenticated"),
                now_ms,
            );
            return crate::VaultResponse::error(
                403,
                "vault_unseal_transport_unauthenticated",
                "peer Shamir unseal share requires cryptographically authenticated Iroh transport identity",
            );
        };
        let parsed: crate::replication::UnsealShareRequest = match serde_json::from_slice(body) {
            Ok(parsed) => parsed,
            Err(err) => {
                return crate::VaultResponse::error(
                    400,
                    "vault_bad_request",
                    format!("invalid unseal_share request body: {err}"),
                );
            }
        };
        if let Err(err) = molten_vault_core::validate_slug("requester_machine", &parsed.requester_machine) {
            return crate::VaultResponse::from_secret_error(&err);
        }
        if verified != parsed.requester_machine {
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

        if !config.allowed_machines.contains(verified) {
            let _ = self.store.record_unseal_share_decision(
                verified,
                false,
                Some("unseal_machine_not_allowlisted"),
                now_ms,
            );
            return crate::VaultResponse::error(
                403,
                "vault_unseal_unauthorized",
                format!("machine `{verified}` is not in the peer unseal allowlist"),
            );
        }

        match self.store.is_machine_revoked(verified) {
            Ok(true) => {
                let _ = self.store.record_unseal_share_decision(verified, false, Some("machine_revoked"), now_ms);
                return crate::VaultResponse::error(
                    403,
                    "secret_machine_revoked",
                    format!("machine `{verified}` is revoked"),
                );
            }
            Ok(false) => {}
            Err(err) => return crate::VaultResponse::error(500, "secret_store", err),
        }

        let requires_uki = self.uki_policy.requires_attestation_for(verified);
        let requires_gen = config.requires_generation_for(verified);
        if requires_uki || requires_gen {
            let Some(ref authority_pubkey) = config.boot_attestation_authority else {
                let _ = self.store.record_unseal_share_decision(
                    verified,
                    false,
                    Some("boot_attestation_authority_unconfigured"),
                    now_ms,
                );
                return crate::VaultResponse::error(
                    403,
                    "vault_boot_attestation_unconfigured",
                    "UKI/generation policy requires a pinned boot_attestation_authority public key",
                );
            };
            let Some(ref attestation) = parsed.boot_attestation else {
                let _ =
                    self.store.record_unseal_share_decision(verified, false, Some("boot_attestation_missing"), now_ms);
                return crate::VaultResponse::error(
                    403,
                    "vault_boot_attestation_missing",
                    format!("machine `{verified}` must present a signed boot attestation for peer unseal"),
                );
            };
            if let Err((code, message)) =
                crate::replication::verify_boot_attestation(authority_pubkey, attestation, verified, now_ms)
            {
                self.store.record_uki_attestation_denial(None, verified, Some("aspen-vault.service"), code, now_ms);
                let _ = self.store.record_unseal_share_decision(verified, false, Some(code), now_ms);
                return crate::VaultResponse::error(403, "vault_boot_attestation_denied", message);
            }
            if let Err(denial) = self.uki_policy.verify(verified, Some(attestation.measured_uki_blake3.as_str())) {
                self.store.record_uki_attestation_denial(
                    None,
                    verified,
                    Some("aspen-vault.service"),
                    denial.reason_code(),
                    now_ms,
                );
                let _ = self.store.record_unseal_share_decision(verified, false, Some(denial.reason_code()), now_ms);
                return crate::VaultResponse::error(403, "secret_uki_attestation_denied", denial.to_string());
            }
            if let Err((code, message)) = config.verify_generation(verified, Some(attestation.generation)) {
                let _ = self.store.record_unseal_share_decision(verified, false, Some(code), now_ms);
                return crate::VaultResponse::error(403, "vault_generation_denied", message);
            }
        }

        let local_commitment = config.local_share.commitment_hex();
        if let Some(ref expected) = parsed.expected_commitment_blake3
            && expected != &local_commitment
        {
            let _ = self.store.record_unseal_share_decision(verified, false, Some("commitment_mismatch"), now_ms);
            return crate::VaultResponse::error(
                409,
                "vault_commitment_mismatch",
                "requested KEK share commitment does not match this node's share",
            );
        }

        let reveal_receipt = match self.store.record_unseal_share_decision(verified, true, None, now_ms) {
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

    fn authorize_replica_caller(
        &self,
        verified_machine: Option<&str>,
        claimed_replica: Option<&str>,
        is_loopback_http: bool,
        require_replica_membership: bool,
    ) -> core::result::Result<(), crate::VaultResponse> {
        if let Some(verified) = verified_machine {
            if !self.replica_peers.contains_key(verified) {
                return Err(crate::VaultResponse::error(
                    403,
                    "vault_replica_unauthorized",
                    format!("peer `{verified}` is not an enrolled vault replica"),
                ));
            }
            return Ok(());
        }
        if !is_loopback_http {
            return Err(crate::VaultResponse::error(
                403,
                "vault_loopback_required",
                "HTTP replication endpoints are restricted to loopback; use authenticated Iroh /onix/vault/1 across hosts",
            ));
        }
        if require_replica_membership {
            let Some(node) = claimed_replica else {
                return Err(crate::VaultResponse::error(
                    403,
                    "vault_replica_unauthorized",
                    "loopback replication call requires an enrolled replica identifier",
                ));
            };
            if !self.replica_peers.contains_key(node) {
                return Err(crate::VaultResponse::error(
                    403,
                    "vault_replica_unauthorized",
                    format!("node `{node}` is not in this vault's configured replica set"),
                ));
            }
        }
        Ok(())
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

//! Direct-LAN Iroh ALPN `/onix/secrets/1` and `/onix/vault/1` server and client for the native
//! Aspen Vault Authority.
//!
//! Security invariants:
//! - Every connecting peer is cryptographically authenticated via its Iroh Ed25519 `EndpointId`.
//! - Unknown `EndpointId`s are immediately rejected and audited; authenticated peers are mapped to
//!   their enrolled logical machine name, preventing machine-identity spoofing.
//! - Stream reads and writes are strictly bounded in both size and duration.

/// Canonical ALPN protocol identifier for direct-LAN secret fetches.
pub const ALPN_ONIX_SECRETS_V1: &[u8] = b"/onix/secrets/1";
/// Canonical ALPN protocol identifier for direct-LAN Vault HA RPC (fetch, sync, replicate,
/// unseal-share, status).
pub const ALPN_ONIX_VAULT_V1: &[u8] = b"/onix/vault/1";
/// Maximum request payload size over `/onix/secrets/1` (64 KiB).
pub const MAX_IROH_REQUEST_BYTES: u64 = 64 * 1024;
/// Maximum response payload size over `/onix/secrets/1` (2 MiB).
pub const MAX_IROH_RESPONSE_BYTES: u64 = 2 * 1024 * 1024;
/// Maximum request payload size over `/onix/vault/1` (2 MiB, covers encrypted replication entries).
pub const MAX_IROH_VAULT_REQUEST_BYTES: u64 = 2 * 1024 * 1024;
/// Maximum response payload size over `/onix/vault/1` (16 MiB, covers verified catalog snapshots).
pub const MAX_IROH_VAULT_RESPONSE_BYTES: u64 = crate::persist::MAX_VAULT_CATALOG_BYTES;
const MAX_IROH_KEY_FILE_BYTES: u64 = 128;
const DEFAULT_STREAM_TIMEOUT_SECS: u64 = 10;

/// Tagged JSON RPC request envelope transmitted over direct-LAN Iroh ALPN `/onix/vault/1`.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum VaultIrohRpcRequest {
    Fetch {
        id: String,
        unit: String,
        #[serde(default)]
        #[serde(skip_serializing_if = "Option::is_none")]
        machine: Option<String>,
        #[serde(default)]
        #[serde(skip_serializing_if = "Option::is_none")]
        capability_token: Option<String>,
        #[serde(default)]
        #[serde(skip_serializing_if = "Option::is_none")]
        measured_uki_blake3: Option<String>,
        #[serde(default)]
        #[serde(skip_serializing_if = "Option::is_none")]
        lease_id: Option<String>,
    },
    Sync {
        last_applied_index: u64,
        #[serde(default)]
        #[serde(skip_serializing_if = "Option::is_none")]
        catalog_root_blake3: Option<String>,
    },
    ReplicateEntry {
        entry: Box<molten_vault_core::VaultLogEntry>,
    },
    UnsealShare {
        requester_machine: String,
        #[serde(default)]
        #[serde(skip_serializing_if = "Option::is_none")]
        expected_commitment_blake3: Option<String>,
        #[serde(default)]
        #[serde(skip_serializing_if = "Option::is_none")]
        measured_uki_blake3: Option<String>,
        #[serde(default)]
        #[serde(skip_serializing_if = "Option::is_none")]
        generation: Option<u64>,
    },
    Status,
}

/// Running direct-LAN Iroh Vault server bound to ALPNs `/onix/secrets/1` and `/onix/vault/1`.
pub struct VaultIrohServer {
    endpoint: ::iroh::Endpoint,
    shutdown_tx: tokio::sync::watch::Sender<bool>,
    task: tokio::task::JoinHandle<()>,
}

impl VaultIrohServer {
    /// Bind a direct-LAN Iroh endpoint (`RelayMode::Disabled`) serving ALPNs `/onix/secrets/1`
    /// and `/onix/vault/1`.
    ///
    /// # Errors
    /// Returns a diagnostic if binding the Iroh endpoint fails.
    pub async fn bind(
        bind_addr: Option<std::net::SocketAddr>,
        secret_key: ::iroh::SecretKey,
        peer_map: std::sync::Arc<crate::VaultPeerMap>,
        service: crate::VaultAuthorityService,
    ) -> core::result::Result<Self, String> {
        let mut builder = ::iroh::Endpoint::builder(::iroh::endpoint::presets::Minimal)
            .relay_mode(::iroh::RelayMode::Disabled)
            .secret_key(secret_key)
            .alpns(vec![ALPN_ONIX_SECRETS_V1.to_vec(), ALPN_ONIX_VAULT_V1.to_vec()]);
        if let Some(addr) = bind_addr {
            builder = builder
                .clear_ip_transports()
                .bind_addr(addr)
                .map_err(|err| format!("cannot configure vault Iroh bind addr {addr}: {err}"))?;
        }
        let endpoint = builder.bind().await.map_err(|err| format!("cannot bind vault Iroh endpoint: {err}"))?;

        let accept_endpoint = endpoint.clone();
        let (shutdown_tx, mut shutdown_rx) = tokio::sync::watch::channel(false);
        let task = tokio::spawn(async move {
            loop {
                tokio::select! {
                    changed = shutdown_rx.changed() => {
                        if changed.is_err() || *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    incoming = accept_endpoint.accept() => {
                        let Some(incoming) = incoming else {
                            break;
                        };
                        let peers = std::sync::Arc::clone(&peer_map);
                        let svc = service.clone();
                        tokio::spawn(async move {
                            handle_incoming_connection(incoming, peers, svc).await;
                        });
                    }
                }
            }
        });

        Ok(Self {
            endpoint,
            shutdown_tx,
            task,
        })
    }

    /// Cryptographic Ed25519 `EndpointId` of this vault authority server.
    #[must_use]
    pub fn endpoint_id(&self) -> ::iroh::EndpointId {
        self.endpoint.id()
    }

    /// Direct dialing address (`EndpointAddr`) for LAN clients.
    #[must_use]
    pub fn endpoint_addr(&self) -> ::iroh::EndpointAddr {
        self.endpoint.addr()
    }

    /// Signal graceful shutdown, wait for accept loop exit, and close the Iroh endpoint.
    pub async fn shutdown(self) {
        let _ = self.shutdown_tx.send(true);
        drop(self.task.await);
        self.endpoint.close().await;
    }
}

/// Direct-LAN Iroh client for ALPNs `/onix/secrets/1` and `/onix/vault/1`.
pub struct VaultIrohClient {
    endpoint: ::iroh::Endpoint,
    timeout: std::time::Duration,
}

impl VaultIrohClient {
    /// Bind an ephemeral direct-LAN Iroh client endpoint authenticated with `secret_key`.
    ///
    /// # Errors
    /// Returns a diagnostic if binding the client endpoint fails.
    pub async fn bind(secret_key: ::iroh::SecretKey) -> core::result::Result<Self, String> {
        let endpoint = ::iroh::Endpoint::builder(::iroh::endpoint::presets::Minimal)
            .relay_mode(::iroh::RelayMode::Disabled)
            .secret_key(secret_key)
            .bind()
            .await
            .map_err(|err| format!("cannot bind vault Iroh client endpoint: {err}"))?;
        Ok(Self {
            endpoint,
            timeout: std::time::Duration::from_secs(DEFAULT_STREAM_TIMEOUT_SECS),
        })
    }

    /// Cryptographic Ed25519 `EndpointId` of this client.
    #[must_use]
    pub fn endpoint_id(&self) -> ::iroh::EndpointId {
        self.endpoint.id()
    }

    /// Dial `target` over `/onix/secrets/1`, verify the server's Ed25519 `EndpointId`, send a JSON
    /// fetch payload, and return the parsed JSON response.
    ///
    /// # Errors
    /// Returns a diagnostic if connecting, peer verification, streaming, or JSON decoding fails.
    pub async fn fetch_secret_json(
        &self,
        target: ::iroh::EndpointAddr,
        payload: &serde_json::Value,
    ) -> core::result::Result<serde_json::Value, String> {
        let raw_payload =
            serde_json::to_vec(payload).map_err(|err| format!("cannot encode Iroh fetch payload: {err}"))?;
        self.exchange_json(target, ALPN_ONIX_SECRETS_V1, &raw_payload, MAX_IROH_RESPONSE_BYTES).await
    }

    /// Send a typed [`VaultIrohRpcRequest`] to `target` over direct-LAN ALPN `/onix/vault/1`.
    ///
    /// # Errors
    /// Returns a diagnostic on transport, peer-ID mismatch, timeout, or JSON error.
    pub async fn vault_rpc(
        &self,
        target: ::iroh::EndpointAddr,
        request: &VaultIrohRpcRequest,
    ) -> core::result::Result<serde_json::Value, String> {
        let raw_payload =
            serde_json::to_vec(request).map_err(|err| format!("cannot encode Iroh vault RPC payload: {err}"))?;
        self.exchange_json(target, ALPN_ONIX_VAULT_V1, &raw_payload, MAX_IROH_VAULT_RESPONSE_BYTES).await
    }

    /// Pull a catch-up [`molten_vault_core::VaultPeerDelta`] from `target` over `/onix/vault/1`.
    ///
    /// # Errors
    /// Returns a diagnostic on transport, remote error status, or decode failure.
    pub async fn sync_from_peer(
        &self,
        target: ::iroh::EndpointAddr,
        last_applied_index: u64,
        catalog_root_blake3: Option<&str>,
    ) -> core::result::Result<molten_vault_core::VaultPeerDelta, String> {
        let mut resp = self
            .vault_rpc(target, &VaultIrohRpcRequest::Sync {
                last_applied_index,
                catalog_root_blake3: catalog_root_blake3.map(ToOwned::to_owned),
            })
            .await?;
        let status = take_response_status(&mut resp);
        if !(200..300).contains(&status) {
            return Err(format!("iroh /onix/vault/1 sync returned status {status}: {resp}"));
        }
        serde_json::from_value(resp).map_err(|err| format!("invalid VaultPeerDelta from Iroh peer: {err}"))
    }

    /// Push one [`molten_vault_core::VaultLogEntry`] to `target` over `/onix/vault/1`.
    ///
    /// # Errors
    /// Returns a diagnostic on transport or remote rejection.
    pub async fn replicate_entry_to_peer(
        &self,
        target: ::iroh::EndpointAddr,
        entry: &molten_vault_core::VaultLogEntry,
    ) -> core::result::Result<serde_json::Value, String> {
        let mut resp = self
            .vault_rpc(target, &VaultIrohRpcRequest::ReplicateEntry {
                entry: Box::new(entry.clone()),
            })
            .await?;
        let status = take_response_status(&mut resp);
        if !(200..300).contains(&status) {
            return Err(format!("iroh /onix/vault/1 replicate returned status {status}: {resp}"));
        }
        Ok(resp)
    }

    /// Request a peer's Shamir KEK unseal share over authenticated direct-LAN `/onix/vault/1`.
    ///
    /// # Errors
    /// Returns a diagnostic on transport, policy denial, or decode failure.
    pub async fn fetch_unseal_share(
        &self,
        target: ::iroh::EndpointAddr,
        req: &crate::replication::UnsealShareRequest,
    ) -> core::result::Result<crate::replication::UnsealShareReply, String> {
        let mut resp = self
            .vault_rpc(target, &VaultIrohRpcRequest::UnsealShare {
                requester_machine: req.requester_machine.clone(),
                expected_commitment_blake3: req.expected_commitment_blake3.clone(),
                measured_uki_blake3: req.measured_uki_blake3.clone(),
                generation: req.generation,
            })
            .await?;
        let status = take_response_status(&mut resp);
        if !(200..300).contains(&status) {
            return Err(format!("iroh /onix/vault/1 unseal_share returned status {status}: {resp}"));
        }
        serde_json::from_value(resp).map_err(|err| format!("invalid UnsealShareReply from Iroh peer: {err}"))
    }

    /// Query a peer's replication status over `/onix/vault/1`.
    ///
    /// # Errors
    /// Returns a diagnostic on transport or decode failure.
    pub async fn vault_status(
        &self,
        target: ::iroh::EndpointAddr,
    ) -> core::result::Result<crate::store::VaultReplicationStatus, String> {
        let mut resp = self.vault_rpc(target, &VaultIrohRpcRequest::Status).await?;
        let status = take_response_status(&mut resp);
        if !(200..300).contains(&status) {
            return Err(format!("iroh /onix/vault/1 status returned status {status}: {resp}"));
        }
        serde_json::from_value(resp).map_err(|err| format!("invalid VaultReplicationStatus from Iroh peer: {err}"))
    }

    /// Close the underlying Iroh endpoint cleanly.
    pub async fn close(self) {
        self.endpoint.close().await;
    }

    async fn exchange_json(
        &self,
        target: ::iroh::EndpointAddr,
        alpn: &[u8],
        raw_payload: &[u8],
        max_response_bytes: u64,
    ) -> core::result::Result<serde_json::Value, String> {
        let expected_id = target.id;
        let max_response = usize::try_from(max_response_bytes).map_err(|err| err.to_string())?;
        let raw_response = tokio::time::timeout(self.timeout, async {
            let conn = self
                .endpoint
                .connect(target, alpn)
                .await
                .map_err(|err| format!("iroh vault connect failed: {err}"))?;
            if conn.remote_id() != expected_id {
                conn.close(1_u32.into(), b"endpoint id mismatch");
                return Err(String::from("iroh remote endpoint id mismatch"));
            }
            let (mut send, mut recv) =
                conn.open_bi().await.map_err(|err| format!("iroh vault open_bi failed: {err}"))?;
            send.write_all(raw_payload).await.map_err(|err| format!("iroh vault write failed: {err}"))?;
            send.finish().map_err(|err| format!("iroh vault finish failed: {err}"))?;
            let bytes = recv.read_to_end(max_response).await.map_err(|err| format!("iroh vault read failed: {err}"))?;
            conn.close(0_u32.into(), b"done");
            Ok::<Vec<u8>, String>(bytes)
        })
        .await
        .map_err(|_| String::from("iroh vault request timed out"))??;

        serde_json::from_slice(&raw_response).map_err(|err| format!("iroh vault response is not JSON: {err}"))
    }
}

/// Load a 32-byte raw or 64-character hex Ed25519 Iroh secret key from disk (refusing symlinks).
///
/// # Errors
/// Returns a diagnostic if the file is missing, a symlink, oversized, or malformed.
pub fn load_iroh_secret_key(path: &std::path::Path) -> core::result::Result<::iroh::SecretKey, String> {
    let mut raw = crate::persist::read_bounded_regular_file(path, MAX_IROH_KEY_FILE_BYTES)
        .map_err(|err| format!("cannot read vault Iroh key file: {err}"))?;
    let parsed = parse_secret_key_bytes(&raw);
    zeroize::Zeroize::zeroize(&mut raw);
    let mut key_bytes = parsed?;
    let key = ::iroh::SecretKey::from_bytes(&key_bytes);
    zeroize::Zeroize::zeroize(&mut key_bytes);
    Ok(key)
}

fn take_response_status(body: &mut serde_json::Value) -> u16 {
    let Some(obj) = body.as_object_mut() else {
        return 500;
    };
    obj.remove("status").and_then(|v| v.as_u64()).and_then(|n| u16::try_from(n).ok()).unwrap_or(200)
}

fn parse_secret_key_bytes(raw: &[u8]) -> core::result::Result<[u8; 32], String> {
    if raw.len() == 32 {
        let mut out = [0_u8; 32];
        out.copy_from_slice(raw);
        return Ok(out);
    }
    let text = core::str::from_utf8(raw)
        .map_err(|_| String::from("iroh secret key must be 32 raw bytes or 64 hex characters"))?
        .trim();
    let decoded = hex::decode(text).map_err(|err| format!("invalid hex iroh secret key: {err}"))?;
    let mut out = [0_u8; 32];
    if decoded.len() != 32 {
        return Err(String::from("hex iroh secret key must decode to exactly 32 bytes"));
    }
    out.copy_from_slice(&decoded);
    Ok(out)
}

async fn handle_incoming_connection(
    incoming: ::iroh::endpoint::Incoming,
    peer_map: std::sync::Arc<crate::VaultPeerMap>,
    service: crate::VaultAuthorityService,
) {
    let Ok(conn) = incoming.await else {
        return;
    };
    let alpn = conn.alpn().to_vec();
    let is_secrets_v1 = alpn.as_slice() == ALPN_ONIX_SECRETS_V1;
    let is_vault_v1 = alpn.as_slice() == ALPN_ONIX_VAULT_V1;
    if !is_secrets_v1 && !is_vault_v1 {
        conn.close(1_u32.into(), b"unsupported alpn");
        return;
    }
    let peer_id = conn.remote_id();
    let Some(verified_machine) = peer_map.machine_for(&peer_id).map(ToOwned::to_owned) else {
        service.store().record_external_fetch_denial(
            None,
            "unknown-iroh-peer",
            None,
            "unknown_iroh_endpoint_id",
            crate::now_unix_ms(),
        );
        conn.close(1_u32.into(), b"unauthorized peer");
        return;
    };

    let stream_timeout = std::time::Duration::from_secs(DEFAULT_STREAM_TIMEOUT_SECS);
    while let Ok(Ok((send, recv))) = tokio::time::timeout(stream_timeout, conn.accept_bi()).await {
        if is_vault_v1 {
            handle_vault_rpc_stream(send, recv, service.clone(), &verified_machine, stream_timeout).await;
        } else {
            handle_fetch_stream(send, recv, service.clone(), &verified_machine, stream_timeout).await;
        }
    }
}

async fn handle_fetch_stream(
    mut send: ::iroh::endpoint::SendStream,
    mut recv: ::iroh::endpoint::RecvStream,
    service: crate::VaultAuthorityService,
    verified_machine: &str,
    stream_timeout: std::time::Duration,
) {
    let Ok(max_req) = usize::try_from(MAX_IROH_REQUEST_BYTES) else {
        drop(send.reset(1_u32.into()));
        return;
    };
    let raw_request = match tokio::time::timeout(stream_timeout, recv.read_to_end(max_req)).await {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(_)) | Err(_) => {
            drop(send.reset(0_u32.into()));
            drop(recv.stop(0_u32.into()));
            return;
        }
    };

    let response = service.handle_fetch(&raw_request, Some(verified_machine), crate::now_unix_ms());
    write_iroh_response(send, response, stream_timeout).await;
}

async fn handle_vault_rpc_stream(
    mut send: ::iroh::endpoint::SendStream,
    mut recv: ::iroh::endpoint::RecvStream,
    service: crate::VaultAuthorityService,
    verified_machine: &str,
    stream_timeout: std::time::Duration,
) {
    let Ok(max_req) = usize::try_from(MAX_IROH_VAULT_REQUEST_BYTES) else {
        drop(send.reset(1_u32.into()));
        return;
    };
    let raw_request = match tokio::time::timeout(stream_timeout, recv.read_to_end(max_req)).await {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(_)) | Err(_) => {
            drop(send.reset(0_u32.into()));
            drop(recv.stop(0_u32.into()));
            return;
        }
    };

    let now_ms = crate::now_unix_ms();
    let response = match serde_json::from_slice::<VaultIrohRpcRequest>(&raw_request) {
        Ok(VaultIrohRpcRequest::Fetch {
            id,
            unit,
            machine,
            capability_token,
            measured_uki_blake3,
            lease_id,
        }) => {
            let fetch_body = serde_json::to_vec(&crate::VaultFetchRequest {
                id,
                unit,
                machine,
                capability_token,
                measured_uki_blake3,
                lease_id,
            });
            match fetch_body {
                Ok(bytes) => service.handle_fetch(&bytes, Some(verified_machine), now_ms),
                Err(err) => crate::VaultResponse::error(500, "vault_encode", err.to_string()),
            }
        }
        Ok(VaultIrohRpcRequest::Sync {
            last_applied_index,
            catalog_root_blake3,
        }) => {
            let sync_body = serde_json::to_vec(&crate::replication::VaultSyncRequest {
                last_applied_index,
                catalog_root_blake3,
                requester_node: Some(verified_machine.to_owned()),
            });
            match sync_body {
                Ok(bytes) => service.handle_sync(&bytes),
                Err(err) => crate::VaultResponse::error(500, "vault_encode", err.to_string()),
            }
        }
        Ok(VaultIrohRpcRequest::ReplicateEntry { entry }) => {
            let repl_body = serde_json::to_vec(&serde_json::json!({ "entry": entry }));
            match repl_body {
                Ok(bytes) => service.handle_replicate_entry(&bytes),
                Err(err) => crate::VaultResponse::error(500, "vault_encode", err.to_string()),
            }
        }
        Ok(VaultIrohRpcRequest::UnsealShare {
            requester_machine,
            expected_commitment_blake3,
            measured_uki_blake3,
            generation,
        }) => {
            let share_body = serde_json::to_vec(&crate::replication::UnsealShareRequest {
                requester_machine,
                expected_commitment_blake3,
                measured_uki_blake3,
                generation,
            });
            match share_body {
                Ok(bytes) => service.handle_unseal_share(&bytes, Some(verified_machine), None, now_ms),
                Err(err) => crate::VaultResponse::error(500, "vault_encode", err.to_string()),
            }
        }
        Ok(VaultIrohRpcRequest::Status) => service.handle_vault_status(),
        Err(err) => crate::VaultResponse::error(400, "vault_bad_request", format!("invalid /onix/vault/1 RPC: {err}")),
    };
    write_iroh_response(send, response, stream_timeout).await;
}

async fn write_iroh_response(
    mut send: ::iroh::endpoint::SendStream,
    response: crate::VaultResponse,
    stream_timeout: std::time::Duration,
) {
    let mut body = response.body;
    if let Some(obj) = body.as_object_mut() {
        obj.insert(String::from("status"), serde_json::json!(response.status));
    }
    let Ok(encoded) = serde_json::to_vec(&body) else {
        drop(send.reset(1_u32.into()));
        return;
    };

    let write_outcome = tokio::time::timeout(stream_timeout, async {
        send.write_all(&encoded).await.map_err(|err| err.to_string())?;
        send.finish().map_err(|err| err.to_string())?;
        let _stopped = send.stopped().await;
        Ok::<(), String>(())
    })
    .await;

    if !matches!(write_outcome, Ok(Ok(()))) {
        drop(send.reset(0_u32.into()));
    }
}

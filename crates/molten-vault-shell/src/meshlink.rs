//! Direct-LAN Iroh ALPN `/onix/secrets/1` server and client for the native Aspen Vault Authority.
//!
//! Security invariants:
//! - Every connecting peer is cryptographically authenticated via its Iroh Ed25519 `EndpointId`.
//! - Unknown `EndpointId`s are immediately rejected and audited; authenticated peers are mapped to
//!   their enrolled logical machine name, preventing machine-identity spoofing.
//! - Stream reads and writes are strictly bounded in both size and duration.

/// Canonical ALPN protocol identifier for direct-LAN secret fetches.
pub const ALPN_ONIX_SECRETS_V1: &[u8] = b"/onix/secrets/1";
/// Maximum request payload size over `/onix/secrets/1` (64 KiB).
pub const MAX_IROH_REQUEST_BYTES: u64 = 64 * 1024;
/// Maximum response payload size over `/onix/secrets/1` (2 MiB).
pub const MAX_IROH_RESPONSE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_IROH_KEY_FILE_BYTES: u64 = 128;
const DEFAULT_STREAM_TIMEOUT_SECS: u64 = 10;

/// Running direct-LAN Iroh Vault server bound to ALPN `/onix/secrets/1`.
pub struct AuthorityIrohServer {
    endpoint: ::iroh::Endpoint,
    shutdown_tx: tokio::sync::watch::Sender<bool>,
    task: tokio::task::JoinHandle<()>,
}

impl AuthorityIrohServer {
    /// Bind a direct-LAN Iroh endpoint (`RelayMode::Disabled`) serving ALPN `/onix/secrets/1`.
    ///
    /// # Errors
    /// Returns a diagnostic if binding the Iroh endpoint fails.
    pub async fn bind(
        bind_addr: Option<std::net::SocketAddr>,
        secret_key: ::iroh::SecretKey,
        peer_map: std::sync::Arc<crate::AuthorityPeerMap>,
        service: crate::SecretAuthorityService,
    ) -> core::result::Result<Self, String> {
        let mut builder = ::iroh::Endpoint::builder(::iroh::endpoint::presets::Minimal)
            .relay_mode(::iroh::RelayMode::Disabled)
            .secret_key(secret_key)
            .alpns(vec![ALPN_ONIX_SECRETS_V1.to_vec()]);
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
            let mut connections = tokio::task::JoinSet::new();
            loop {
                tokio::select! {
                    changed = shutdown_rx.changed() => {
                        if changed.is_err() || *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    Some(joined) = connections.join_next(), if !connections.is_empty() => {
                        if let Err(join_err) = joined {
                            debug_assert!(!join_err.is_panic(), "vault Iroh connection task panicked: {join_err}");
                        }
                    }
                    incoming = accept_endpoint.accept() => {
                        let Some(incoming) = incoming else {
                            break;
                        };
                        let peers = std::sync::Arc::clone(&peer_map);
                        let svc = service.clone();
                        connections.spawn(async move {
                            handle_incoming_connection(incoming, peers, svc).await;
                        });
                    }
                }
            }
            connections.abort_all();
            while let Some(joined) = connections.join_next().await {
                debug_assert!(!joined.is_err_and(|e| e.is_panic()));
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
        let _closed = self.shutdown_tx.send(true).is_err();
        if let Err(join_err) = self.task.await {
            debug_assert!(!join_err.is_panic(), "vault Iroh accept task panicked: {join_err}");
        }
        self.endpoint.close().await;
    }
}

/// Direct-LAN Iroh client for ALPN `/onix/secrets/1`.
pub struct AuthorityIrohClient {
    endpoint: ::iroh::Endpoint,
    timeout: std::time::Duration,
}

impl AuthorityIrohClient {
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
        let expected_id = target.id;
        let max_response = usize::try_from(MAX_IROH_RESPONSE_BYTES).map_err(|err| err.to_string())?;
        let raw_response = tokio::time::timeout(self.timeout, async {
            let conn = self
                .endpoint
                .connect(target, ALPN_ONIX_SECRETS_V1)
                .await
                .map_err(|err| format!("iroh secrets connect failed: {err}"))?;
            if conn.remote_id() != expected_id {
                conn.close(1_u32.into(), b"endpoint id mismatch");
                return Err(String::from("iroh remote endpoint id mismatch"));
            }
            let (mut send, mut recv) =
                conn.open_bi().await.map_err(|err| format!("iroh secrets open_bi failed: {err}"))?;
            send.write_all(&raw_payload).await.map_err(|err| format!("iroh secrets write failed: {err}"))?;
            send.finish().map_err(|err| format!("iroh secrets finish failed: {err}"))?;
            let bytes =
                recv.read_to_end(max_response).await.map_err(|err| format!("iroh secrets read failed: {err}"))?;
            conn.close(0_u32.into(), b"done");
            Ok::<Vec<u8>, String>(bytes)
        })
        .await
        .map_err(|_| String::from("iroh secrets request timed out"))??;

        debug_assert!(!raw_payload.is_empty());
        debug_assert!((raw_response.len() as u64) <= MAX_IROH_RESPONSE_BYTES);
        serde_json::from_slice(&raw_response).map_err(|err| format!("iroh secrets response is not JSON: {err}"))
    }

    /// Close the underlying Iroh endpoint cleanly.
    pub async fn close(self) {
        self.endpoint.close().await;
    }
}

/// Load a 32-byte raw or 64-character hex Ed25519 Iroh secret key from disk (refusing symlinks
/// and immutable store paths).
///
/// # Errors
/// Returns a diagnostic if the file is missing, a symlink, inside an immutable store, oversized,
/// or malformed.
pub fn load_iroh_secret_key(path: &std::path::Path) -> core::result::Result<::iroh::SecretKey, String> {
    crate::persist::reject_immutable_store_path(path, "vault Iroh key file")?;
    let mut raw = crate::persist::read_bounded_regular_file(path, MAX_IROH_KEY_FILE_BYTES)
        .map_err(|err| format!("cannot read vault Iroh key file: {err}"))?;
    let parsed = parse_secret_key_bytes(&raw);
    zeroize::Zeroize::zeroize(&mut raw);
    let mut key_bytes = parsed?;
    let key = ::iroh::SecretKey::from_bytes(&key_bytes);
    zeroize::Zeroize::zeroize(&mut key_bytes);
    Ok(key)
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
    peer_map: std::sync::Arc<crate::AuthorityPeerMap>,
    service: crate::SecretAuthorityService,
) {
    let Ok(conn) = incoming.await else {
        return;
    };
    if conn.alpn() != ALPN_ONIX_SECRETS_V1 {
        conn.close(1_u32.into(), b"unsupported alpn");
        return;
    }
    let peer_id = conn.remote_id();
    let Some(verified_machine) = peer_map.machine_for(&peer_id).map(ToOwned::to_owned) else {
        service.store().record_external_fetch_denial(molten_vault_core::FetchDenialInput {
            id: None,
            machine: "unknown-iroh-peer",
            unit: None,
            reason: "unknown_iroh_endpoint_id",
            now_ms: service.now_ms(),
        });
        conn.close(1_u32.into(), b"unauthorized peer");
        return;
    };

    let stream_timeout = std::time::Duration::from_secs(DEFAULT_STREAM_TIMEOUT_SECS);
    debug_assert_eq!(conn.alpn(), ALPN_ONIX_SECRETS_V1);
    debug_assert!(!verified_machine.is_empty());
    while let Ok(Ok((send, recv))) = tokio::time::timeout(stream_timeout, conn.accept_bi()).await {
        handle_fetch_stream(send, recv, service.clone(), &verified_machine, stream_timeout).await;
    }
}

async fn handle_fetch_stream(
    mut send: ::iroh::endpoint::SendStream,
    mut recv: ::iroh::endpoint::RecvStream,
    service: crate::SecretAuthorityService,
    verified_machine: &str,
    stream_timeout: std::time::Duration,
) {
    let Ok(max_req) = usize::try_from(MAX_IROH_REQUEST_BYTES) else {
        let _closed = send.reset(1_u32.into()).is_err();
        return;
    };
    let raw_request = match tokio::time::timeout(stream_timeout, recv.read_to_end(max_req)).await {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(_)) | Err(_) => {
            let _closed = send.reset(0_u32.into()).is_err();
            let _stopped = recv.stop(0_u32.into()).is_err();
            return;
        }
    };

    let response = service.handle_fetch(&raw_request, Some(verified_machine), service.now_ms());
    let mut body = response.body;
    if let Some(obj) = body.as_object_mut() {
        obj.insert(String::from("status"), serde_json::json!(response.status));
    }
    let Ok(encoded) = serde_json::to_vec(&body) else {
        let _closed = send.reset(1_u32.into()).is_err();
        return;
    };

    debug_assert!((raw_request.len() as u64) <= MAX_IROH_REQUEST_BYTES);
    debug_assert!(!encoded.is_empty());
    let write_outcome = tokio::time::timeout(stream_timeout, async {
        send.write_all(&encoded).await.map_err(|err| err.to_string())?;
        send.finish().map_err(|err| err.to_string())?;
        let _stopped = send.stopped().await;
        Ok::<(), String>(())
    })
    .await;

    if !matches!(write_outcome, Ok(Ok(()))) {
        let _closed = send.reset(0_u32.into()).is_err();
    }
}

//! `hyper` HTTP/1.1 server for the native Aspen Vault Authority (`/v1/secrets/*`).

use http_body_util::BodyExt;

/// Maximum accepted HTTP request body size (2 MiB — accommodates 1 MiB base64 secret + JSON).
pub const MAX_HTTP_REQUEST_BYTES: u64 = 2 * 1024 * 1024;
/// Optional transport-authenticated peer machine header set by trusted TLS/mTLS proxies.
pub const VERIFIED_MACHINE_HEADER: &str = "x-aspen-verified-machine";
/// Optional operator actor header.
pub const ACTOR_HEADER: &str = "x-aspen-actor";
/// Optional measured UKI BLAKE3 boot-hash attestation header (`X-Aspen-Measured-Uki`).
pub const MEASURED_UKI_HEADER: &str = "x-aspen-measured-uki";

/// Running native Aspen Vault Authority HTTP server handle.
#[derive(Debug)]
pub struct AuthorityHttpServer {
    local_addr: std::net::SocketAddr,
    shutdown_tx: tokio::sync::watch::Sender<bool>,
    task: tokio::task::JoinHandle<()>,
}

impl AuthorityHttpServer {
    /// Bind `listen_addr` and start serving `/v1/secrets/*` over HTTP/1.1.
    ///
    /// # Errors
    /// Returns a diagnostic if binding the TCP listener fails.
    pub async fn bind(
        listen_addr: std::net::SocketAddr,
        service: crate::SecretAuthorityService,
    ) -> core::result::Result<Self, String> {
        let listener = tokio::net::TcpListener::bind(listen_addr)
            .await
            .map_err(|err| format!("cannot bind vault HTTP listener on {listen_addr}: {err}"))?;
        let local_addr =
            listener.local_addr().map_err(|err| format!("cannot inspect bound vault HTTP address: {err}"))?;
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
                            debug_assert!(!join_err.is_panic(), "vault HTTP connection task panicked: {join_err}");
                        }
                    }
                    accepted = listener.accept() => {
                        match accepted {
                            Ok((stream, _peer_addr)) => {
                                let svc = service.clone();
                                connections.spawn(async move {
                                    let io = hyper_util::rt::TokioIo::new(stream);
                                    let handler = hyper::service::service_fn(move |req| {
                                        let svc = svc.clone();
                                        async move {
                                            Ok::<_, core::convert::Infallible>(dispatch_http_request(svc, req).await)
                                        }
                                    });
                                    hyper::server::conn::http1::Builder::new().serve_connection(io, handler).await
                                });
                            }
                            Err(_) => {
                                break;
                            }
                        }
                    }
                }
            }
            connections.abort_all();
            while let Some(joined) = connections.join_next().await {
                if let Err(join_err) = joined {
                    debug_assert!(!join_err.is_panic(), "vault HTTP connection task panicked: {join_err}");
                }
            }
        });

        Ok(Self {
            local_addr,
            shutdown_tx,
            task,
        })
    }

    /// Actual bound socket address (useful when binding port `0` in tests).
    #[must_use]
    pub const fn local_addr(&self) -> std::net::SocketAddr {
        self.local_addr
    }

    /// Signal graceful shutdown and wait for the listener task to exit.
    pub async fn shutdown(self) {
        if self.shutdown_tx.send(true).is_err() {
            // Accept loop already exited before shutdown was signaled.
        }
        if let Err(join_err) = self.task.await {
            debug_assert!(!join_err.is_panic(), "vault HTTP listener task panicked: {join_err}");
        }
    }
}

async fn dispatch_http_request(
    service: crate::SecretAuthorityService,
    req: hyper::Request<hyper::body::Incoming>,
) -> hyper::Response<http_body_util::Full<bytes::Bytes>> {
    let method = req.method().clone();
    let path = req.uri().path().trim_end_matches('/').to_owned();
    let query = req.uri().query().map(ToOwned::to_owned);
    let verified_machine = header_string(&req, VERIFIED_MACHINE_HEADER);
    let actor = header_string(&req, ACTOR_HEADER);
    let measured_uki = header_string(&req, MEASURED_UKI_HEADER);

    let max_bytes = usize::try_from(MAX_HTTP_REQUEST_BYTES).map_or(2 * 1024 * 1024, |n| n);
    let collected = match http_body_util::Limited::new(req.into_body(), max_bytes).collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(_) => {
            return into_hyper_response(crate::AuthorityResponse::error(
                413,
                "secret_payload_too_large",
                format!("request body exceeds {MAX_HTTP_REQUEST_BYTES}-byte limit"),
            ));
        }
    };

    let now_ms = service.now_ms();
    let reply = match (method, path.as_str()) {
        (hyper::Method::POST, "/v1/secrets/put") => {
            service.handle_put(&collected, actor.as_deref(), crate::SecretWriteMode::Upsert, now_ms)
        }
        (hyper::Method::POST, "/v1/secrets/rotate") => {
            service.handle_put(&collected, actor.as_deref(), crate::SecretWriteMode::RotateOnly, now_ms)
        }
        (hyper::Method::POST, "/v1/secrets/fetch") => {
            service.handle_fetch_with_uki(&collected, verified_machine.as_deref(), measured_uki.as_deref(), now_ms)
        }
        (hyper::Method::GET, "/v1/secrets/list" | "/v1/secrets") => service.handle_list(),
        (hyper::Method::POST, "/v1/secrets/revoke-machine") => {
            service.handle_revoke_machine(&collected, actor.as_deref(), now_ms)
        }
        (hyper::Method::POST, "/v1/secrets/restore-machine") => {
            service.handle_restore_machine(&collected, actor.as_deref(), now_ms)
        }
        (hyper::Method::GET, "/v1/secrets/audit") => service.handle_audit(query.as_deref()),
        (hyper::Method::GET, "/v1/secrets/health") => service.handle_health(),
        (
            _,
            "/v1/secrets"
            | "/v1/secrets/put"
            | "/v1/secrets/rotate"
            | "/v1/secrets/fetch"
            | "/v1/secrets/list"
            | "/v1/secrets/revoke-machine"
            | "/v1/secrets/restore-machine"
            | "/v1/secrets/audit"
            | "/v1/secrets/health",
        ) => crate::AuthorityResponse::error(405, "vault_method_not_allowed", "method not allowed on this route"),
        _ => crate::AuthorityResponse::error(404, "vault_not_found", "unknown vault endpoint"),
    };

    debug_assert!((collected.len() as u64) <= MAX_HTTP_REQUEST_BYTES);
    debug_assert!((100..600).contains(&reply.status));
    into_hyper_response(reply)
}

/// Strictly restricted HTTP/1.1 dispatcher for local `AF_UNIX` `SO_PEERCRED` peers.
///
/// Allows ONLY `POST /v1/secrets/fetch` (with `verified_machine` pinned to the kernel-verified
/// `SO_PEERCRED` principal) and `GET /v1/secrets/health`. All administrative routes (`/put`,
/// `/rotate`, `/revoke-machine`, `/restore-machine`, `/list`, `/audit`) fail closed with `403
/// vault_unix_route_forbidden`, and client `X-Aspen-Verified-Machine` / `X-Aspen-Actor` headers
/// are completely ignored.
#[cfg(unix)]
pub(crate) async fn dispatch_unix_peer_request(
    service: crate::SecretAuthorityService,
    req: hyper::Request<hyper::body::Incoming>,
    verified_principal: &str,
) -> hyper::Response<http_body_util::Full<bytes::Bytes>> {
    let method = req.method().clone();
    let path = req.uri().path().trim_end_matches('/').to_owned();
    let measured_uki = header_string(&req, MEASURED_UKI_HEADER);

    let max_bytes = usize::try_from(MAX_HTTP_REQUEST_BYTES).map_or(2 * 1024 * 1024, |n| n);
    let collected = match http_body_util::Limited::new(req.into_body(), max_bytes).collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(_) => {
            return into_hyper_response(crate::AuthorityResponse::error(
                413,
                "secret_payload_too_large",
                format!("request body exceeds {MAX_HTTP_REQUEST_BYTES}-byte limit"),
            ));
        }
    };

    let now_ms = service.now_ms();
    let reply = match (method, path.as_str()) {
        (hyper::Method::POST, "/v1/secrets/fetch") => {
            service.handle_fetch_with_uki(&collected, Some(verified_principal), measured_uki.as_deref(), now_ms)
        }
        (hyper::Method::GET, "/v1/secrets/health") => service.handle_health(),
        (
            _,
            "/v1/secrets"
            | "/v1/secrets/put"
            | "/v1/secrets/rotate"
            | "/v1/secrets/list"
            | "/v1/secrets/revoke-machine"
            | "/v1/secrets/restore-machine"
            | "/v1/secrets/audit",
        ) => {
            service.store().record_external_fetch_denial(molten_vault_core::FetchDenialInput {
                id: None,
                machine: verified_principal,
                unit: None,
                reason: "unix_admin_route_forbidden",
                now_ms,
            });
            crate::AuthorityResponse::error(
                403,
                "vault_unix_route_forbidden",
                "AF_UNIX SO_PEERCRED listener allows only POST /v1/secrets/fetch and GET /v1/secrets/health",
            )
        }
        (_, "/v1/secrets/fetch" | "/v1/secrets/health") => {
            crate::AuthorityResponse::error(405, "vault_method_not_allowed", "method not allowed on this route")
        }
        _ => crate::AuthorityResponse::error(404, "vault_not_found", "unknown vault endpoint"),
    };

    debug_assert!((collected.len() as u64) <= MAX_HTTP_REQUEST_BYTES);
    debug_assert!(!verified_principal.is_empty());
    into_hyper_response(reply)
}

fn header_string(req: &hyper::Request<hyper::body::Incoming>, name: &str) -> Option<String> {
    req.headers()
        .get(name)
        .and_then(|val| val.to_str().ok())
        .map(str::trim)
        .filter(|val| !val.is_empty())
        .map(ToOwned::to_owned)
}

pub(crate) fn into_hyper_response(
    reply: crate::AuthorityResponse,
) -> hyper::Response<http_body_util::Full<bytes::Bytes>> {
    let status = hyper::StatusCode::from_u16(reply.status).unwrap_or(hyper::StatusCode::INTERNAL_SERVER_ERROR);
    let body_bytes = serde_json::to_vec(&reply.body).unwrap_or_else(|_| b"{}".to_vec());
    hyper::Response::builder()
        .status(status)
        .header(hyper::header::CONTENT_TYPE, "application/json")
        .body(http_body_util::Full::new(bytes::Bytes::from(body_bytes)))
        .unwrap_or_else(|_| hyper::Response::new(http_body_util::Full::new(bytes::Bytes::from_static(b"{}"))))
}

//! `AF_UNIX` listener with kernel-verified `SO_PEERCRED` (`uid`, `gid`, `pid`) authentication for
//! local `aspen-vault` secret fetches.
//!
//! Security invariants:
//! - Refuses symlink parent directories and symlink target socket paths before bind.
//! - Sets socket file permissions to `0o660` immediately upon bind.
//! - Extracts kernel-verified `SO_PEERCRED` via `tokio::net::UnixStream::peer_cred()` without any
//!   `unsafe` code and fails closed with HTTP `403 vault_peercred_unauthorized` on any UID not
//!   explicitly mapped in [`PeerCredentialPolicy`].
//! - Overrides any client-supplied `X-Aspen-Verified-Machine` header with the kernel-authenticated
//!   principal mapped from `uid`.

use std::os::unix::fs::DirBuilderExt;
use std::os::unix::fs::FileTypeExt;
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

use http_body_util::BodyExt;

/// Socket mode enforced on bound `AF_UNIX` vault listeners (`rw-rw----`).
pub const UNIX_SOCKET_MODE: u32 = 0o660;
const UNIX_STAGE_DIR_MODE: u32 = 0o700;
const MAX_PEER_POLICY_BYTES: u64 = 1_048_576;
static STAGE_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Kernel-verified Unix domain socket peer identity (`SO_PEERCRED`).
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub struct PeerCredential {
    pub uid: u32,
    pub gid: u32,
    pub pid: Option<i32>,
}

/// Fail-closed allowlist mapping kernel-verified Unix UIDs to validated Aspen vault principals /
/// logical machine slugs.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Default)]
#[derive(Eq)]
#[derive(PartialEq)]
pub struct PeerCredentialPolicy {
    allowed_uids: std::collections::BTreeMap<u32, String>,
}

impl PeerCredentialPolicy {
    /// Construct an empty (deny-all) peer credential policy.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            allowed_uids: std::collections::BTreeMap::new(),
        }
    }

    /// Enroll `uid` mapped to validated vault principal / machine slug `principal`.
    ///
    /// # Errors
    /// Returns a diagnostic if `principal` fails strict slug validation.
    pub fn allow_uid(&mut self, uid: u32, principal: impl Into<String>) -> core::result::Result<(), String> {
        let principal = principal.into();
        molten_vault_core::validate_slug("peercred.principal", &principal)
            .map_err(|err| format!("invalid peercred principal `{principal}` for uid {uid}: {err}"))?;
        self.allowed_uids.insert(uid, principal);
        Ok(())
    }

    /// Fail-closed authorization check mapping `cred.uid` to its enrolled vault principal.
    ///
    /// # Errors
    /// Returns an authorization denial message if `cred.uid` is not in the allowlist.
    pub fn authorize(&self, cred: &PeerCredential) -> core::result::Result<&str, String> {
        self.allowed_uids.get(&cred.uid).map(String::as_str).ok_or_else(|| {
            format!(
                "unauthorized Unix peer uid={} gid={} pid={:?} is not in vault allowlist",
                cred.uid, cred.gid, cred.pid
            )
        })
    }

    /// Number of enrolled UIDs.
    #[must_use]
    pub fn len(&self) -> u64 {
        const { assert!(usize::BITS <= u64::BITS) };
        self.allowed_uids.len() as u64
    }

    /// True if no UIDs are enrolled (deny-all).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.allowed_uids.is_empty()
    }

    /// Load a JSON UID allowlist (`{ "1000": "aspen1" }` or `{ "allowed_uids": { "1000": "aspen1" }
    /// }`), refusing symlinks outside `/mantle/store/` and `/nix/store/` and malformed UIDs or
    /// slugs.
    ///
    /// # Errors
    /// Returns a diagnostic on I/O, JSON, UID parsing, or slug validation error.
    pub fn load_json_file(path: &std::path::Path) -> core::result::Result<Self, String> {
        let raw = crate::persist::read_bounded_declarative_config_file(path, MAX_PEER_POLICY_BYTES)?;
        let value: serde_json::Value = serde_json::from_slice(&raw)
            .map_err(|err| format!("peer allowlist {} is invalid JSON: {err}", path.display()))?;
        let obj = value
            .as_object()
            .ok_or_else(|| format!("peer allowlist {} must be a JSON object", path.display()))?;
        let table = match obj.get("allowed_uids") {
            Some(inner) => inner
                .as_object()
                .ok_or_else(|| format!("peer allowlist {} `allowed_uids` must be an object", path.display()))?,
            None => obj,
        };
        let mut policy = Self::new();
        for (raw_uid, raw_principal) in table {
            let uid = raw_uid
                .parse::<u32>()
                .map_err(|err| format!("invalid UID key `{raw_uid}` in peer allowlist: {err}"))?;
            let principal = raw_principal
                .as_str()
                .ok_or_else(|| format!("peer allowlist entry for uid `{raw_uid}` must be a string"))?;
            policy.allow_uid(uid, principal)?;
        }
        Ok(policy)
    }
}

/// Running `AF_UNIX` Aspen Vault Authority server handle with kernel `SO_PEERCRED` enforcement.
#[derive(Debug)]
pub struct VaultUnixServer {
    socket_path: std::path::PathBuf,
    shutdown_tx: tokio::sync::watch::Sender<bool>,
    task: tokio::task::JoinHandle<()>,
}

impl VaultUnixServer {
    /// Bind an `AF_UNIX` listener at `unix_socket_path` with `0o660` permissions and symlink-safe
    /// parent/target validation, authenticating every connection with `SO_PEERCRED`.
    ///
    /// # Errors
    /// Returns a diagnostic if symlink checks, socket binding, or `chmod 0660` fails.
    pub async fn bind(
        unix_socket_path: std::path::PathBuf,
        policy: std::sync::Arc<PeerCredentialPolicy>,
        service: crate::VaultAuthorityService,
    ) -> core::result::Result<Self, String> {
        validate_symlink_safe_socket_path(&unix_socket_path)?;
        let parent = unix_socket_path.parent().filter(|dir| !dir.as_os_str().is_empty()).ok_or_else(|| {
            format!("unix_socket_path {} must have an explicit parent directory", unix_socket_path.display())
        })?;

        // Stage bind inside a private 0700 sibling directory, apply 0660 permissions BEFORE
        // publishing, and atomically rename into `unix_socket_path` so the socket is never exposed
        // under permissive umask bits.
        let stage_id = STAGE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let stage_dir = parent.join(format!(".aspen-vault-sock-stage.{}.{stage_id}", std::process::id()));
        std::fs::DirBuilder::new()
            .mode(UNIX_STAGE_DIR_MODE)
            .create(&stage_dir)
            .map_err(|err| format!("cannot create private socket stage dir {}: {err}", stage_dir.display()))?;

        let staged_socket = stage_dir.join("vault.sock");
        let bind_and_publish = (|| -> core::result::Result<tokio::net::UnixListener, String> {
            let listener = tokio::net::UnixListener::bind(&staged_socket)
                .map_err(|err| format!("cannot bind staged AF_UNIX socket {}: {err}", staged_socket.display()))?;
            std::fs::set_permissions(&staged_socket, std::fs::Permissions::from_mode(UNIX_SOCKET_MODE)).map_err(
                |err| format!("cannot set 0660 mode on staged AF_UNIX socket {}: {err}", staged_socket.display()),
            )?;
            std::fs::rename(&staged_socket, &unix_socket_path).map_err(|err| {
                format!(
                    "cannot atomically publish AF_UNIX socket {} -> {}: {err}",
                    staged_socket.display(),
                    unix_socket_path.display()
                )
            })?;
            Ok(listener)
        })();

        let listener = match bind_and_publish {
            Ok(listener) => {
                std::fs::remove_dir(&stage_dir).map_err(|cleanup_err| {
                    format!("cannot remove AF_UNIX staging dir {}: {cleanup_err}", stage_dir.display())
                })?;
                listener
            }
            Err(err) => {
                let mut detail = err;
                if let Err(cleanup_err) = std::fs::remove_file(&staged_socket)
                    && cleanup_err.kind() != std::io::ErrorKind::NotFound
                {
                    detail = format!("{detail} (staged socket cleanup failed: {cleanup_err})");
                }
                if let Err(cleanup_err) = std::fs::remove_dir(&stage_dir)
                    && cleanup_err.kind() != std::io::ErrorKind::NotFound
                {
                    detail = format!("{detail} (staging dir cleanup failed: {cleanup_err})");
                }
                return Err(detail);
            }
        };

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
                            debug_assert!(!join_err.is_panic(), "vault AF_UNIX connection task panicked: {join_err}");
                        }
                    }
                    accepted = listener.accept() => {
                        match accepted {
                            Ok((stream, _peer_addr)) => {
                                let svc = service.clone();
                                let pol = std::sync::Arc::clone(&policy);
                                connections.spawn(async move {
                                    serve_unix_connection(stream, pol, svc).await
                                });
                            }
                            Err(_) => break,
                        }
                    }
                }
            }
            connections.abort_all();
            while let Some(joined) = connections.join_next().await {
                if let Err(join_err) = joined {
                    debug_assert!(!join_err.is_panic(), "vault AF_UNIX connection task panicked: {join_err}");
                }
            }
        });

        Ok(Self {
            socket_path: unix_socket_path,
            shutdown_tx,
            task,
        })
    }

    /// Filesystem path of the bound `AF_UNIX` socket.
    #[must_use]
    pub fn socket_path(&self) -> &std::path::Path {
        &self.socket_path
    }

    /// Signal graceful shutdown, wait for the accept loop to exit, and clean up the socket path.
    pub async fn shutdown(self) {
        if self.shutdown_tx.send(true).is_err() {
            // Accept loop already exited before shutdown was signaled.
        }
        if let Err(join_err) = self.task.await {
            debug_assert!(!join_err.is_panic(), "vault AF_UNIX accept task panicked: {join_err}");
        }
        if let Ok(meta) = std::fs::symlink_metadata(&self.socket_path)
            && !meta.file_type().is_symlink()
            && meta.file_type().is_socket()
            && std::fs::remove_file(&self.socket_path).is_err()
        {
            // Socket file was already unlinked concurrently during shutdown.
        }
    }
}

async fn serve_unix_connection(
    stream: tokio::net::UnixStream,
    policy: std::sync::Arc<PeerCredentialPolicy>,
    service: crate::VaultAuthorityService,
) -> core::result::Result<(), hyper::Error> {
    let auth_result = match stream.peer_cred() {
        Ok(ucred) => {
            let cred = PeerCredential {
                uid: ucred.uid(),
                gid: ucred.gid(),
                pid: ucred.pid(),
            };
            match policy.authorize(&cred) {
                Ok(principal) => Ok(principal.to_owned()),
                Err(reason) => {
                    service.store().record_external_fetch_denial(
                        None,
                        &format!("uid-{}", cred.uid),
                        None,
                        "peercred_uid_unauthorized",
                        service.now_ms(),
                    );
                    Err(reason)
                }
            }
        }
        Err(err) => {
            service.store().record_external_fetch_denial(
                None,
                "unix-unknown",
                None,
                "peercred_unavailable",
                service.now_ms(),
            );
            Err(format!("cannot read SO_PEERCRED: {err}"))
        }
    };

    let io = hyper_util::rt::TokioIo::new(stream);
    let handler = hyper::service::service_fn(move |req| {
        let svc = service.clone();
        let auth = auth_result.clone();
        async move {
            let response = match auth {
                Ok(principal) => crate::http::dispatch_unix_peer_request(svc, req, &principal).await,
                Err(reason) => crate::http::into_hyper_response(crate::VaultResponse::error(
                    403,
                    "vault_peercred_unauthorized",
                    reason,
                )),
            };
            Ok::<_, core::convert::Infallible>(response)
        }
    });
    hyper::server::conn::http1::Builder::new().serve_connection(io, handler).await
}

/// Validate that `socket_path` has a real non-symlink parent directory and is not a symlink or
/// non-socket file; removes a stale socket file if present.
///
/// # Errors
/// Returns a diagnostic on missing/invalid parent, symlink parent/target, or non-socket conflict.
pub fn validate_symlink_safe_socket_path(socket_path: &std::path::Path) -> core::result::Result<(), String> {
    if socket_path.as_os_str().is_empty() {
        return Err(String::from("unix_socket_path must not be empty"));
    }
    crate::persist::reject_immutable_store_path(socket_path, "unix_socket_path")?;
    let parent = socket_path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .ok_or_else(|| format!("unix_socket_path {} must have an explicit parent directory", socket_path.display()))?;
    let parent_meta = std::fs::symlink_metadata(parent)
        .map_err(|err| format!("cannot inspect unix socket parent {}: {err}", parent.display()))?;
    if parent_meta.file_type().is_symlink() {
        return Err(format!("unix socket parent {} must not be a symlink", parent.display()));
    }
    if !parent_meta.file_type().is_dir() {
        return Err(format!("unix socket parent {} must be a directory", parent.display()));
    }
    match std::fs::symlink_metadata(socket_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!("unix socket path {} must not be a symlink", socket_path.display()));
            }
            if !meta.file_type().is_socket() {
                return Err(format!(
                    "unix socket path {} already exists and is not a Unix domain socket",
                    socket_path.display()
                ));
            }
            std::fs::remove_file(socket_path)
                .map_err(|err| format!("cannot remove stale unix socket {}: {err}", socket_path.display()))?;
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => {
            return Err(format!("cannot inspect unix socket path {}: {err}", socket_path.display()));
        }
    }
    Ok(())
}

/// Send one JSON HTTP/1.1 request over an `AF_UNIX` socket to [`VaultUnixServer`].
///
/// # Errors
/// Returns a diagnostic if connecting, sending, or decoding the JSON response fails.
pub async fn send_unix_http_request(
    socket_path: &std::path::Path,
    method: hyper::Method,
    path: &str,
    body: Option<&serde_json::Value>,
) -> core::result::Result<crate::VaultClientReply, String> {
    let stream = tokio::net::UnixStream::connect(socket_path)
        .await
        .map_err(|err| format!("cannot connect to vault AF_UNIX socket {}: {err}", socket_path.display()))?;
    let io = hyper_util::rt::TokioIo::new(stream);
    let (mut sender, conn) = hyper::client::conn::http1::handshake(io)
        .await
        .map_err(|err| format!("vault AF_UNIX HTTP handshake failed: {err}"))?;
    let conn_task = tokio::spawn(conn);

    let payload = match body {
        Some(json) => serde_json::to_vec(json).map_err(|err| format!("cannot encode JSON body: {err}"))?,
        None => Vec::new(),
    };
    let req = hyper::Request::builder()
        .method(method)
        .uri(path)
        .header(hyper::header::HOST, "localhost")
        .header(hyper::header::CONTENT_TYPE, "application/json")
        .body(http_body_util::Full::new(bytes::Bytes::from(payload)))
        .map_err(|err| format!("cannot build AF_UNIX HTTP request: {err}"))?;

    let resp = sender.send_request(req).await.map_err(|err| format!("vault AF_UNIX HTTP request failed: {err}"))?;
    let status = resp.status().as_u16();
    let bytes = resp
        .into_body()
        .collect()
        .await
        .map_err(|err| format!("cannot read vault AF_UNIX response body: {err}"))?
        .to_bytes();
    conn_task.abort();
    let parsed: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|err| format!("vault AF_UNIX response is not valid JSON: {err}"))?;
    Ok(crate::VaultClientReply { status, body: parsed })
}

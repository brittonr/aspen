//! `AF_UNIX` server bind, staged atomic publication, and per-connection `SO_PEERCRED` dispatch.

use std::os::unix::fs::DirBuilderExt;
use std::os::unix::fs::FileTypeExt;
use std::os::unix::fs::PermissionsExt;

const UNIX_STAGE_DIR_MODE: u32 = 0o700;
static STAGE_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Running `AF_UNIX` Aspen Vault Authority server handle with kernel `SO_PEERCRED` enforcement.
#[derive(Debug)]
pub struct AuthorityUnixServer {
    socket_path: std::path::PathBuf,
    shutdown_tx: tokio::sync::watch::Sender<bool>,
    task: tokio::task::JoinHandle<()>,
}

impl AuthorityUnixServer {
    /// Bind an `AF_UNIX` listener at `unix_socket_path` with `0o660` permissions and symlink-safe
    /// parent/target validation, authenticating every connection with `SO_PEERCRED`.
    ///
    /// # Errors
    /// Returns a diagnostic if symlink checks, socket binding, or `chmod 0660` fails.
    pub async fn bind(
        unix_socket_path: std::path::PathBuf,
        policy: std::sync::Arc<super::PeerCredentialPolicy>,
        service: crate::SecretAuthorityService,
    ) -> core::result::Result<Self, String> {
        let listener = stage_and_publish_listener(&unix_socket_path)?;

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
        let is_regular_socket = std::fs::symlink_metadata(&self.socket_path)
            .is_ok_and(|meta| !meta.file_type().is_symlink() && meta.file_type().is_socket());
        if is_regular_socket && std::fs::remove_file(&self.socket_path).is_err() {
            // Socket file was already unlinked concurrently during shutdown.
        }
    }
}

fn stage_and_publish_listener(
    unix_socket_path: &std::path::Path,
) -> core::result::Result<tokio::net::UnixListener, String> {
    super::validate_symlink_safe_socket_path(unix_socket_path)?;
    let parent = unix_socket_path.parent().filter(|dir| !dir.as_os_str().is_empty()).ok_or_else(|| {
        format!("unix_socket_path {} must have an explicit parent directory", unix_socket_path.display())
    })?;

    // Stage bind inside a private 0700 sibling directory, apply 0660 permissions BEFORE
    // publishing, and atomically rename into `unix_socket_path` so the socket is never exposed
    // under permissive umask bits.
    let stage_id = STAGE_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let stage_dir = parent.join(format!(".aspen-vault-sock-stage.{}.{stage_id}", std::process::id()));
    std::fs::DirBuilder::new()
        .mode(UNIX_STAGE_DIR_MODE)
        .create(&stage_dir)
        .map_err(|err| format!("cannot create private socket stage dir {}: {err}", stage_dir.display()))?;

    let staged_socket = stage_dir.join("vault.sock");
    let bind_and_publish = (|| -> core::result::Result<tokio::net::UnixListener, String> {
        let listener = tokio::net::UnixListener::bind(&staged_socket)
            .map_err(|err| format!("cannot bind staged AF_UNIX socket {}: {err}", staged_socket.display()))?;
        std::fs::set_permissions(&staged_socket, std::fs::Permissions::from_mode(super::UNIX_SOCKET_MODE)).map_err(
            |err| format!("cannot set 0660 mode on staged AF_UNIX socket {}: {err}", staged_socket.display()),
        )?;
        std::fs::rename(&staged_socket, unix_socket_path).map_err(|err| {
            format!(
                "cannot atomically publish AF_UNIX socket {} -> {}: {err}",
                staged_socket.display(),
                unix_socket_path.display()
            )
        })?;
        Ok(listener)
    })();

    match bind_and_publish {
        Ok(listener) => {
            std::fs::remove_dir(&stage_dir).map_err(|cleanup_err| {
                format!("cannot remove AF_UNIX staging dir {}: {cleanup_err}", stage_dir.display())
            })?;
            debug_assert!(unix_socket_path.exists());
            debug_assert!(!stage_dir.exists());
            Ok(listener)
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
            Err(detail)
        }
    }
}

async fn serve_unix_connection(
    stream: tokio::net::UnixStream,
    policy: std::sync::Arc<super::PeerCredentialPolicy>,
    service: crate::SecretAuthorityService,
) -> core::result::Result<(), hyper::Error> {
    let auth_result = match stream.peer_cred() {
        Ok(ucred) => {
            let cred = super::PeerCredential {
                uid: ucred.uid(),
                gid: ucred.gid(),
                pid: ucred.pid(),
            };
            match policy.authorize(&cred) {
                Ok(principal) => Ok(principal.to_owned()),
                Err(reason) => {
                    service.store().record_external_fetch_denial(molten_vault_core::FetchDenialInput {
                        id: None,
                        machine: &format!("uid-{}", cred.uid),
                        unit: None,
                        reason: "peercred_uid_unauthorized",
                        now_ms: service.now_ms(),
                    });
                    Err(reason)
                }
            }
        }
        Err(err) => {
            service.store().record_external_fetch_denial(molten_vault_core::FetchDenialInput {
                id: None,
                machine: "unix-unknown",
                unit: None,
                reason: "peercred_unavailable",
                now_ms: service.now_ms(),
            });
            Err(format!("cannot read SO_PEERCRED: {err}"))
        }
    };

    debug_assert!(auth_result.as_ref().is_ok_and(|p| !p.is_empty()) || auth_result.is_err());
    debug_assert!(auth_result.as_ref().err().is_none_or(|r| !r.is_empty()));
    let io = hyper_util::rt::TokioIo::new(stream);
    let handler = hyper::service::service_fn(move |req| {
        let svc = service.clone();
        let auth = auth_result.clone();
        async move {
            let response = match auth {
                Ok(principal) => crate::listener::dispatch_unix_peer_request(svc, req, &principal).await,
                Err(reason) => crate::listener::into_hyper_response(crate::AuthorityResponse::error(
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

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

mod accept;
mod allowlist;

use std::os::unix::fs::FileTypeExt;

pub use accept::AuthorityUnixServer;
pub use allowlist::PeerCredential;
pub use allowlist::PeerCredentialPolicy;
use http_body_util::BodyExt;

/// Socket mode enforced on bound `AF_UNIX` vault listeners (`rw-rw----`).
pub const UNIX_SOCKET_MODE: u32 = 0o660;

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
    debug_assert!(parent_meta.file_type().is_dir());
    debug_assert!(!socket_path.exists());
    Ok(())
}

/// Send one JSON HTTP/1.1 request over an `AF_UNIX` socket to [`AuthorityUnixServer`].
///
/// # Errors
/// Returns a diagnostic if connecting, sending, or decoding the JSON response fails.
pub async fn send_unix_http_request(
    socket_path: &std::path::Path,
    method: hyper::Method,
    path: &str,
    body: Option<&serde_json::Value>,
) -> core::result::Result<crate::AuthorityClientReply, String> {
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
    debug_assert!((100..600).contains(&status));
    debug_assert!(!bytes.is_empty());
    Ok(crate::AuthorityClientReply { status, body: parsed })
}

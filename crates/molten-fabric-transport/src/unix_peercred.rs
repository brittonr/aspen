//! Async Tokio Linux `AF_UNIX` `SO_PEERCRED` / `SO_PEERPIDFD` local listener & client adapter
//! (`molten.fabric.local-unix-peercred.v1`).
//!
//! Replaces unauthenticated loopback HTTP (`127.0.0.1` / `::1`) for local Aspen fabric clients.
//! Extracts real kernel `SO_PEERCRED` (`uid`, `gid`, `pid`) via
//! `tokio::net::UnixStream::peer_cred`, resolves cgroup/unit provenance via
//! [`PeerPidfdVerifierPort`], validates canonical packed Preserves capability proofsets via
//! `molten-transport-fabric::unix_peercred`, and denies fail-closed before any application frame
//! dispatch.
// r[impl molten.fabric_transport.local_unix_peercred_transport]

use molten_node_host::zero_trust::unix_peercred::PeerPidfdVerifierPort;
#[cfg(unix)]
use tokio::io::AsyncReadExt as _;
#[cfg(unix)]
use tokio::io::AsyncWriteExt as _;

const MAX_RESPONSE_FRAME_BYTES: usize = 16_384;
const STATUS_ADMIT: u8 = 0x01;
const STATUS_DENY: u8 = 0x00;

/// Typed fail-closed error returned by the async local `AF_UNIX` server/client adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalUnixTransportError {
    PolicyDenied(Box<molten_transport_fabric::unix_peercred::CanonicalLocalPeerDenial>),
    Host(molten_node_host::zero_trust::unix_peercred::LocalUnixHostError),
    Io(String),
    FrameTooLarge { len: usize, max: usize },
    UnexpectedStatusByte(u8),
}

impl LocalUnixTransportError {
    #[must_use]
    pub fn policy_issue(&self) -> Option<molten_core::fabric_transport::LocalPeerCredIssue> {
        match self {
            Self::PolicyDenied(denial) => Some(denial.issue),
            Self::Host(molten_node_host::zero_trust::unix_peercred::LocalUnixHostError::Policy(issue)) => Some(*issue),
            _ => None,
        }
    }
}

impl core::fmt::Display for LocalUnixTransportError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::PolicyDenied(denial) => {
                write!(f, "local AF_UNIX admission denied ({}): {}", denial.issue.code(), denial.detail)
            }
            Self::Host(err) => write!(f, "local AF_UNIX host provenance error: {err}"),
            Self::Io(msg) => write!(f, "local AF_UNIX transport I/O error: {msg}"),
            Self::FrameTooLarge { len, max } => {
                write!(f, "local AF_UNIX frame length {len} exceeds maximum {max}")
            }
            Self::UnexpectedStatusByte(byte) => {
                write!(f, "unexpected local AF_UNIX handshake status byte 0x{byte:02x}")
            }
        }
    }
}

impl core::error::Error for LocalUnixTransportError {}

/// Accepted local `AF_UNIX` stream that has passed both kernel `SO_PEERCRED` / provenance
/// verification and explicit scoped capability proofset admission.
#[cfg(unix)]
#[derive(Debug)]
pub struct AdmittedLocalUnixStream {
    pub stream: tokio::net::UnixStream,
    pub admission: molten_transport_fabric::unix_peercred::CanonicalLocalPeerAdmission,
}

/// Async Tokio Linux `AF_UNIX` listener enforcing `molten.fabric.local-unix-peercred.v1` and
/// blocking legacy loopback HTTP binds in `Enforce` mode.
#[cfg(unix)]
#[derive(Debug)]
pub struct LocalUnixPeerCredServer {
    listener: tokio::net::UnixListener,
    policy: molten_core::fabric_transport::LocalPeerAdmissionPolicy,
}

#[cfg(unix)]
impl LocalUnixPeerCredServer {
    /// Validate binding policy and bind an async `AF_UNIX` listener at `socket_path` with `0600`
    /// permissions.
    ///
    /// Attempting to bind [`LocalListenerBindingKind::LoopbackHttpLegacy`] under
    /// [`molten_core::fabric_transport::LocalTransportEnforcementMode::Enforce`] fails closed with
    /// [`LocalPeerCredIssue::LoopbackHttpForbiddenInEnforce`] before opening any socket.
    ///
    /// # Errors
    /// Returns [`LocalUnixTransportError`] on policy denial or bind failure.
    // r[impl molten.fabric_transport.local_unix_peercred_transport]
    pub fn bind(
        socket_path: &std::path::Path,
        binding_kind: molten_core::fabric_transport::LocalListenerBindingKind,
        policy: molten_core::fabric_transport::LocalPeerAdmissionPolicy,
    ) -> Result<Self, LocalUnixTransportError> {
        molten_transport_fabric::unix_peercred::preflight_local_listener_binding(binding_kind, policy.enforcement_mode)
            .map_err(LocalUnixTransportError::PolicyDenied)?;
        if binding_kind != molten_core::fabric_transport::LocalListenerBindingKind::AfUnixPeerCred {
            return Err(LocalUnixTransportError::Io(String::from(
                "LocalUnixPeerCredServer binds AF_UNIX sockets only",
            )));
        }
        molten_core::fabric_transport::validate_local_peer_policy(&policy).map_err(|issue| {
            LocalUnixTransportError::PolicyDenied(Box::new(
                molten_transport_fabric::unix_peercred::build_local_peer_denial(issue, issue.code()),
            ))
        })?;
        molten_node_host::zero_trust::unix_peercred::validate_local_socket_parent_dir(socket_path)
            .map_err(LocalUnixTransportError::Host)?;

        let listener = tokio::net::UnixListener::bind(socket_path)
            .map_err(|err| LocalUnixTransportError::Io(format!("bind {}: {err}", socket_path.display())))?;
        use std::os::unix::fs::PermissionsExt as _;
        let perms = std::fs::Permissions::from_mode(0o600);
        if let Err(err) = std::fs::set_permissions(socket_path, perms) {
            let cleanup_detail = match std::fs::remove_file(socket_path) {
                Ok(()) => String::new(),
                Err(cleanup_err) => format!("; cleanup remove_file failed: {cleanup_err}"),
            };
            return Err(LocalUnixTransportError::Io(format!(
                "failed to set 0600 mode on {}: {err}{cleanup_detail}",
                socket_path.display()
            )));
        }
        Ok(Self { listener, policy })
    }

    #[must_use]
    pub const fn policy(&self) -> &molten_core::fabric_transport::LocalPeerAdmissionPolicy {
        &self.policy
    }

    /// Accept one `AF_UNIX` peer, extract kernel `SO_PEERCRED` (`uid`, `gid`, `pid`), double-check
    /// credentials across [`PeerPidfdVerifierPort`] provenance resolution, decode the client's
    /// canonical packed Preserves capability proofset frame, and reply with an admit/deny receipt
    /// before exposing the stream to application handlers.
    ///
    /// # Errors
    /// Returns [`LocalUnixTransportError`] with the exact [`LocalPeerCredIssue`] variant on
    /// denial, after transmitting a denial reply and closing the connection.
    // r[impl molten.fabric_transport.local_unix_peercred_transport]
    pub async fn accept_admitted(
        &self,
        provenance_port: &dyn PeerPidfdVerifierPort,
    ) -> Result<AdmittedLocalUnixStream, LocalUnixTransportError> {
        let (mut stream, _) = self
            .listener
            .accept()
            .await
            .map_err(|err| LocalUnixTransportError::Io(format!("accept failed: {err}")))?;

        let max_bytes =
            usize::try_from(molten_transport_fabric::unix_peercred::MAX_LOCAL_UNIX_HANDSHAKE_BYTES).unwrap_or(8_192);
        let raw_handshake = match read_bounded_frame(&mut stream, max_bytes).await {
            Ok(bytes) => bytes,
            Err(_) => {
                let denial = Box::new(molten_transport_fabric::unix_peercred::build_local_peer_denial(
                    molten_core::fabric_transport::LocalPeerCredIssue::MissingCapabilityProof,
                    "missing or malformed capability proofset frame",
                ));
                send_denial_reply_best_effort(&mut stream, &denial).await;
                return Err(LocalUnixTransportError::PolicyDenied(denial));
            }
        };

        let handshake = match molten_transport_fabric::unix_peercred::decode_local_unix_handshake(&raw_handshake) {
            Ok(frame) => frame,
            Err(issue) => {
                let denial =
                    Box::new(molten_transport_fabric::unix_peercred::build_local_peer_denial(issue, issue.code()));
                send_denial_reply_best_effort(&mut stream, &denial).await;
                return Err(LocalUnixTransportError::PolicyDenied(denial));
            }
        };

        let cred_before = stream.peer_cred().map_err(|err| {
            LocalUnixTransportError::Host(
                molten_node_host::zero_trust::unix_peercred::LocalUnixHostError::PeerCredLookupFailed(err.to_string()),
            )
        })?;
        let pid_before = cred_before.pid().and_then(|raw| u32::try_from(raw).ok());

        let observation = match molten_node_host::zero_trust::unix_peercred::build_local_peer_observation(
            cred_before.uid(),
            cred_before.gid(),
            pid_before,
            handshake.socket_generation,
            provenance_port,
        ) {
            Ok(obs) => obs,
            Err(molten_node_host::zero_trust::unix_peercred::LocalUnixHostError::Policy(issue)) => {
                let denial =
                    Box::new(molten_transport_fabric::unix_peercred::build_local_peer_denial(issue, issue.code()));
                send_denial_reply_best_effort(&mut stream, &denial).await;
                return Err(LocalUnixTransportError::PolicyDenied(denial));
            }
            Err(host_err) => {
                let denial = Box::new(molten_transport_fabric::unix_peercred::build_local_peer_denial(
                    molten_core::fabric_transport::LocalPeerCredIssue::InvalidObservationPid,
                    &host_err.to_string(),
                ));
                send_denial_reply_best_effort(&mut stream, &denial).await;
                return Err(LocalUnixTransportError::Host(host_err));
            }
        };

        let cred_after = stream.peer_cred().map_err(|err| {
            LocalUnixTransportError::Host(
                molten_node_host::zero_trust::unix_peercred::LocalUnixHostError::PeerCredLookupFailed(err.to_string()),
            )
        })?;
        if cred_after.uid() != cred_before.uid()
            || cred_after.gid() != cred_before.gid()
            || cred_after.pid() != cred_before.pid()
        {
            let err = molten_node_host::zero_trust::unix_peercred::LocalUnixHostError::PidReuseRaceDetected {
                pid: observation.pid,
                detail: "tokio UnixStream SO_PEERCRED changed during provenance extraction",
            };
            let denial = Box::new(molten_transport_fabric::unix_peercred::build_local_peer_denial(
                molten_core::fabric_transport::LocalPeerCredIssue::InvalidObservationPid,
                &err.to_string(),
            ));
            send_denial_reply_best_effort(&mut stream, &denial).await;
            return Err(LocalUnixTransportError::Host(err));
        }

        let admission = match molten_transport_fabric::unix_peercred::admit_local_unix_request(
            &self.policy,
            &observation,
            &handshake,
        ) {
            Ok(admitted) => admitted,
            Err(denial) => {
                send_denial_reply_best_effort(&mut stream, &denial).await;
                return Err(LocalUnixTransportError::PolicyDenied(denial));
            }
        };

        write_admit_reply(&mut stream, &admission.receipt).await?;
        Ok(AdmittedLocalUnixStream { stream, admission })
    }
}

/// Async Tokio Linux `AF_UNIX` client connecting with a canonical packed Preserves capability
/// proofset frame.
#[cfg(unix)]
#[derive(Debug)]
pub struct LocalUnixPeerCredClient;

#[cfg(unix)]
impl LocalUnixPeerCredClient {
    /// Connect to `socket_path`, transmit `handshake` as a length-prefixed canonical packed
    /// Preserves frame, and await the server's admission receipt digest.
    ///
    /// # Errors
    /// Returns [`LocalUnixTransportError`] if the server denies admission or I/O fails.
    // r[impl molten.fabric_transport.local_unix_peercred_transport]
    pub async fn connect_and_handshake(
        socket_path: &std::path::Path,
        handshake: &molten_transport_fabric::unix_peercred::LocalUnixHandshakeFrame,
    ) -> Result<(tokio::net::UnixStream, String), LocalUnixTransportError> {
        let mut stream = tokio::net::UnixStream::connect(socket_path)
            .await
            .map_err(|err| LocalUnixTransportError::Io(format!("connect {}: {err}", socket_path.display())))?;
        let encoded =
            molten_transport_fabric::unix_peercred::encode_local_unix_handshake(handshake).map_err(|issue| {
                LocalUnixTransportError::PolicyDenied(Box::new(
                    molten_transport_fabric::unix_peercred::build_local_peer_denial(issue, issue.code()),
                ))
            })?;
        write_framed_bytes(&mut stream, &encoded).await?;
        let reply = read_bounded_frame(&mut stream, MAX_RESPONSE_FRAME_BYTES).await?;
        let Some((&status, rest)) = reply.split_first() else {
            return Err(LocalUnixTransportError::Io(String::from("empty handshake response")));
        };
        let text = String::from_utf8(rest.to_vec())
            .map_err(|err| LocalUnixTransportError::Io(format!("non-UTF8 handshake reply: {err}")))?;
        match status {
            STATUS_ADMIT => Ok((stream, text)),
            STATUS_DENY => Err(LocalUnixTransportError::Io(format!("server denied local AF_UNIX peer: {text}"))),
            other => Err(LocalUnixTransportError::UnexpectedStatusByte(other)),
        }
    }
}

#[cfg(unix)]
async fn write_framed_bytes(
    stream: &mut tokio::net::UnixStream,
    payload: &[u8],
) -> Result<(), LocalUnixTransportError> {
    let len = u32::try_from(payload.len()).map_err(|_| LocalUnixTransportError::FrameTooLarge {
        len: payload.len(),
        max: usize::try_from(molten_transport_fabric::unix_peercred::MAX_LOCAL_UNIX_HANDSHAKE_BYTES).unwrap_or(8_192),
    })?;
    stream
        .write_all(&len.to_be_bytes())
        .await
        .map_err(|err| LocalUnixTransportError::Io(err.to_string()))?;
    stream.write_all(payload).await.map_err(|err| LocalUnixTransportError::Io(err.to_string()))?;
    stream.flush().await.map_err(|err| LocalUnixTransportError::Io(err.to_string()))
}

#[cfg(unix)]
async fn read_bounded_frame(
    stream: &mut tokio::net::UnixStream,
    max_bytes: usize,
) -> Result<Vec<u8>, LocalUnixTransportError> {
    let mut header = [0_u8; 4];
    stream.read_exact(&mut header).await.map_err(|err| LocalUnixTransportError::Io(err.to_string()))?;
    let raw_len = u32::from_be_bytes(header);
    let len = usize::try_from(raw_len)
        .map_err(|_| LocalUnixTransportError::Io(format!("frame length {raw_len} exceeds platform address space")))?;
    if len > max_bytes {
        return Err(LocalUnixTransportError::FrameTooLarge { len, max: max_bytes });
    }
    let mut buf = vec![0_u8; len];
    if len > 0 {
        stream.read_exact(&mut buf).await.map_err(|err| LocalUnixTransportError::Io(err.to_string()))?;
    }
    Ok(buf)
}

#[cfg(unix)]
async fn write_admit_reply(
    stream: &mut tokio::net::UnixStream,
    receipt: &molten_core::fabric_transport::LocalPeerAdmissionReceipt,
) -> Result<(), LocalUnixTransportError> {
    let mut payload = Vec::with_capacity(1 + receipt.receipt_ref.len());
    payload.push(STATUS_ADMIT);
    payload.extend_from_slice(receipt.receipt_ref.as_bytes());
    write_framed_bytes(stream, &payload).await
}

#[cfg(unix)]
async fn send_denial_reply_best_effort(
    stream: &mut tokio::net::UnixStream,
    denial: &molten_transport_fabric::unix_peercred::CanonicalLocalPeerDenial,
) {
    match write_denial_reply(stream, denial).await {
        Ok(()) => {}
        Err(_reply_err) => {
            // Peer closed or rejected the denial frame; caller returns the primary policy/host
            // denial error without masking it behind a secondary write failure.
        }
    }
}

#[cfg(unix)]
async fn write_denial_reply(
    stream: &mut tokio::net::UnixStream,
    denial: &molten_transport_fabric::unix_peercred::CanonicalLocalPeerDenial,
) -> Result<(), LocalUnixTransportError> {
    let summary = format!("{}:{}", denial.issue.code(), denial.receipt_ref);
    let mut payload = Vec::with_capacity(1 + summary.len());
    payload.push(STATUS_DENY);
    payload.extend_from_slice(summary.as_bytes());
    write_framed_bytes(stream, &payload).await
}

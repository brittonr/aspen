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

#[path = "framing.rs"]
mod framing;

use molten_node_host::zero_trust::unix_peercred::PeerPidfdVerifierPort;

#[cfg(unix)]
pub use self::framing::LocalUnixPeerCredClient;

/// Typed fail-closed error returned by the async local `AF_UNIX` server/client adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum LocalSocketError {
    PolicyDenied(Box<molten_transport_fabric::unix_peercred::CanonicalLocalPeerDenial>),
    Host(molten_node_host::zero_trust::unix_peercred::LocalUnixError),
    Io(String),
    FrameTooLarge { len: usize, max: usize },
    UnexpectedStatusByte(u8),
}

impl LocalSocketError {
    #[must_use]
    pub fn policy_issue(&self) -> Option<molten_core::fabric_transport::LocalPeerCredIssue> {
        type HostFailure = molten_node_host::zero_trust::unix_peercred::LocalUnixError;
        match self {
            Self::PolicyDenied(denial) => Some(denial.issue),
            Self::Host(HostFailure::Policy(issue)) => Some(*issue),
            Self::Host(
                HostFailure::PeerCredLookupFailed(_)
                | HostFailure::ProcfsProvenanceUnavailable(_)
                | HostFailure::PidReuseRaceDetected { .. }
                | HostFailure::ListenerBindFailed(_)
                | HostFailure::AcceptFailed(_),
            )
            | Self::Io(_)
            | Self::FrameTooLarge { .. }
            | Self::UnexpectedStatusByte(_) => None,
        }
    }
}

impl core::fmt::Display for LocalSocketError {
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

impl core::error::Error for LocalSocketError {}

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
    /// Returns [`LocalSocketError`] on policy denial or bind failure.
    // r[impl molten.fabric_transport.local_unix_peercred_transport]
    pub fn bind(
        socket_path: &std::path::Path,
        binding_kind: molten_core::fabric_transport::LocalListenerBindingKind,
        policy: molten_core::fabric_transport::LocalPeerAdmissionPolicy,
    ) -> Result<Self, LocalSocketError> {
        molten_transport_fabric::unix_peercred::preflight_local_listener_binding(binding_kind, policy.enforcement_mode)
            .map_err(LocalSocketError::PolicyDenied)?;
        if binding_kind != molten_core::fabric_transport::LocalListenerBindingKind::AfUnixPeerCred {
            return Err(LocalSocketError::Io(String::from("LocalUnixPeerCredServer binds AF_UNIX sockets only")));
        }
        molten_core::fabric_transport::validate_local_peer_policy(&policy).map_err(|issue| {
            LocalSocketError::PolicyDenied(Box::new(molten_transport_fabric::unix_peercred::build_local_peer_denial(
                issue,
                issue.code(),
            )))
        })?;
        molten_node_host::zero_trust::unix_peercred::validate_local_socket_parent_dir(socket_path)
            .map_err(LocalSocketError::Host)?;

        let listener = tokio::net::UnixListener::bind(socket_path)
            .map_err(|err| LocalSocketError::Io(format!("bind {}: {err}", socket_path.display())))?;
        use std::os::unix::fs::PermissionsExt as _;
        let perms = std::fs::Permissions::from_mode(0o600);
        if let Err(err) = std::fs::set_permissions(socket_path, perms) {
            let cleanup_detail = match std::fs::remove_file(socket_path) {
                Ok(()) => String::new(),
                Err(cleanup_err) => format!("; cleanup remove_file failed: {cleanup_err}"),
            };
            return Err(LocalSocketError::Io(format!(
                "failed to set 0600 mode on {}: {err}{cleanup_detail}",
                socket_path.display()
            )));
        }
        debug_assert_eq!(binding_kind, molten_core::fabric_transport::LocalListenerBindingKind::AfUnixPeerCred);
        debug_assert!(listener.local_addr().is_ok());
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
    /// Returns [`LocalSocketError`] with the exact [`LocalPeerCredIssue`] variant on
    /// denial, after transmitting a denial reply and closing the connection.
    // r[impl molten.fabric_transport.local_unix_peercred_transport]
    pub async fn accept_admitted(
        &self,
        provenance_port: &dyn PeerPidfdVerifierPort,
    ) -> Result<AdmittedLocalUnixStream, LocalSocketError> {
        let (mut stream, _) =
            self.listener.accept().await.map_err(|err| LocalSocketError::Io(format!("accept failed: {err}")))?;
        let handshake = read_and_decode_handshake(&mut stream).await?;
        let observation = verify_peer_observation(&mut stream, handshake.socket_generation, provenance_port).await?;
        let admission = match molten_transport_fabric::unix_peercred::admit_local_unix_request(
            &self.policy,
            &observation,
            &handshake,
        ) {
            Ok(admitted) => admitted,
            Err(denial) => {
                framing::send_denial_reply_best_effort(&mut stream, &denial).await;
                return Err(LocalSocketError::PolicyDenied(denial));
            }
        };
        framing::write_admit_reply(&mut stream, &admission.receipt).await?;
        Ok(AdmittedLocalUnixStream { stream, admission })
    }
}

#[cfg(unix)]
async fn read_and_decode_handshake(
    stream: &mut tokio::net::UnixStream,
) -> Result<molten_transport_fabric::unix_peercred::LocalUnixHandshakeFrame, LocalSocketError> {
    let max_bytes =
        usize::try_from(molten_transport_fabric::unix_peercred::MAX_LOCAL_UNIX_HANDSHAKE_BYTES).unwrap_or(8_192);
    let raw_handshake = match framing::read_bounded_frame(stream, max_bytes).await {
        Ok(bytes) => bytes,
        Err(_) => {
            let denial = Box::new(molten_transport_fabric::unix_peercred::build_local_peer_denial(
                molten_core::fabric_transport::LocalPeerCredIssue::MissingCapabilityProof,
                "missing or malformed capability proofset frame",
            ));
            framing::send_denial_reply_best_effort(stream, &denial).await;
            return Err(LocalSocketError::PolicyDenied(denial));
        }
    };
    match molten_transport_fabric::unix_peercred::decode_local_unix_handshake(&raw_handshake) {
        Ok(frame) => {
            debug_assert!(raw_handshake.len() <= max_bytes);
            debug_assert!(!raw_handshake.is_empty());
            Ok(frame)
        }
        Err(issue) => {
            let denial = Box::new(molten_transport_fabric::unix_peercred::build_local_peer_denial(issue, issue.code()));
            framing::send_denial_reply_best_effort(stream, &denial).await;
            Err(LocalSocketError::PolicyDenied(denial))
        }
    }
}

#[cfg(unix)]
async fn verify_peer_observation(
    stream: &mut tokio::net::UnixStream,
    socket_generation: u64,
    provenance_port: &dyn PeerPidfdVerifierPort,
) -> Result<molten_core::fabric_transport::LocalPeerCredentialObservation, LocalSocketError> {
    let cred_before = read_peer_cred(stream)?;
    let pid_before = cred_before.pid().and_then(|raw| u32::try_from(raw).ok());
    let observation = match molten_node_host::zero_trust::unix_peercred::build_local_peer_observation(
        molten_node_host::zero_trust::unix_peercred::RawPeerCredentials {
            uid: cred_before.uid(),
            gid: cred_before.gid(),
            pid: pid_before,
        },
        socket_generation,
        provenance_port,
    ) {
        Ok(obs) => obs,
        Err(molten_node_host::zero_trust::unix_peercred::LocalUnixError::Policy(issue)) => {
            let denial = Box::new(molten_transport_fabric::unix_peercred::build_local_peer_denial(issue, issue.code()));
            framing::send_denial_reply_best_effort(stream, &denial).await;
            return Err(LocalSocketError::PolicyDenied(denial));
        }
        Err(host_err) => {
            let denial = Box::new(molten_transport_fabric::unix_peercred::build_local_peer_denial(
                molten_core::fabric_transport::LocalPeerCredIssue::InvalidObservationPid,
                &host_err.to_string(),
            ));
            framing::send_denial_reply_best_effort(stream, &denial).await;
            return Err(LocalSocketError::Host(host_err));
        }
    };
    let cred_after = read_peer_cred(stream)?;
    if cred_after.uid() != cred_before.uid()
        || cred_after.gid() != cred_before.gid()
        || cred_after.pid() != cred_before.pid()
    {
        let err = molten_node_host::zero_trust::unix_peercred::LocalUnixError::PidReuseRaceDetected {
            pid: observation.pid,
            detail: "tokio UnixStream SO_PEERCRED changed during provenance extraction",
        };
        let denial = Box::new(molten_transport_fabric::unix_peercred::build_local_peer_denial(
            molten_core::fabric_transport::LocalPeerCredIssue::InvalidObservationPid,
            &err.to_string(),
        ));
        framing::send_denial_reply_best_effort(stream, &denial).await;
        return Err(LocalSocketError::Host(err));
    }
    debug_assert_eq!(cred_after.uid(), cred_before.uid());
    debug_assert_eq!(cred_after.pid(), cred_before.pid());
    Ok(observation)
}

#[cfg(unix)]
fn read_peer_cred(stream: &tokio::net::UnixStream) -> Result<tokio::net::unix::UCred, LocalSocketError> {
    stream.peer_cred().map_err(|err| {
        LocalSocketError::Host(molten_node_host::zero_trust::unix_peercred::LocalUnixError::PeerCredLookupFailed(
            err.to_string(),
        ))
    })
}

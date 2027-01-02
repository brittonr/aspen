//! Linux `AF_UNIX` `SO_PEERCRED` / `SO_PEERPIDFD` host listener and provenance extraction
//! adapter (`molten.fabric.local-unix-peercred.v1`).
//!
//! # Honest `SO_PEERPIDFD` Scope (`#![forbid(unsafe_code)]`)
//! This crate enforces `#![forbid(unsafe_code)]` with zero `libc`/`rustix` dependencies.
//! On Linux/Unix, [`extract_unix_peer_observation`] reads real kernel `SO_PEERCRED` (`uid`, `gid`,
//! `pid`) via `UnixStream::peer_cred()`, reads bounded `/proc/<pid>/{status,stat,cgroup}`
//! provenance, and double-checks `(uid, gid, pid, starttime)` before and after procfs reads.
//! Because raw `getsockopt(SO_PEERPIDFD)` requires platform FFI outside `#![forbid(unsafe_code)]`,
//! the safe default [`ProcfsPeerProvenanceInspector`] honestly reports
//! [`LocalPeerAuthMechanism::SoPeerCredOnly`] (`is_pidfd_verified = false`) and NEVER fabricates
//! `is_pidfd_verified = true`. Hosts enforcing `requires_pidfd_verification = true` MUST supply a
//! verified [`PeerPidfdVerifierPort`] implementation (for example an OnixOS kernel pidfd bridge).
// r[impl molten.fabric_transport.local_unix_peercred_transport]

#[path = "../peercred/procdata.rs"]
mod procdata;

pub use procdata::inspect_linux_procfs_peer_provenance;
pub use procdata::parse_cgroup_v2_and_unit;

/// Typed fail-closed error returned by the host local `AF_UNIX` peer-credential listener/adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum LocalUnixError {
    Policy(molten_core::fabric_transport::LocalPeerCredIssue),
    PeerCredLookupFailed(String),
    ProcfsProvenanceUnavailable(String),
    PidReuseRaceDetected { pid: u32, detail: &'static str },
    ListenerBindFailed(String),
    AcceptFailed(String),
}

impl core::fmt::Display for LocalUnixError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Policy(issue) => write!(f, "local AF_UNIX policy denied: {}", issue.code()),
            Self::PeerCredLookupFailed(err) => write!(f, "SO_PEERCRED lookup failed: {err}"),
            Self::ProcfsProvenanceUnavailable(err) => write!(f, "procfs peer provenance unavailable: {err}"),
            Self::PidReuseRaceDetected { pid, detail } => {
                write!(f, "PID-reuse or credential mismatch detected for pid {pid}: {detail}")
            }
            Self::ListenerBindFailed(err) => write!(f, "local AF_UNIX listener bind failed: {err}"),
            Self::AcceptFailed(err) => write!(f, "local AF_UNIX accept failed: {err}"),
        }
    }
}

impl core::error::Error for LocalUnixError {}

/// Verified cgroup and systemd unit provenance extracted for a connected local peer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerCgroupProvenance {
    pub cgroup_class_ref: String,
    pub systemd_unit_ref: String,
    pub auth_mechanism: molten_core::fabric_transport::LocalPeerAuthMechanism,
    pub is_pidfd_verified: bool,
}

/// Kernel `SO_PEERCRED` identity `(uid, gid, pid)` with a resolved non-zero process ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerCredentials {
    pub uid: u32,
    pub gid: u32,
    pub pid: u32,
}

/// Raw kernel `SO_PEERCRED` identity `(uid, gid, Option<pid>)` prior to PID validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawPeerCredentials {
    pub uid: u32,
    pub gid: u32,
    pub pid: Option<u32>,
}

/// Hexagonal port for resolving race-free `SO_PEERPIDFD` peer provenance (cgroup class and
/// systemd unit) given kernel `SO_PEERCRED` credentials.
pub trait PeerPidfdVerifierPort: Send + Sync {
    fn resolve_provenance(&self, creds: PeerCredentials) -> Result<PeerCgroupProvenance, LocalUnixError>;
}

/// Safe pure-Rust `/proc/<pid>` provenance inspector (zero `unsafe`).
///
/// Reads `/proc/<pid>/status`, `/proc/<pid>/stat`, and `/proc/<pid>/cgroup` with bounded reads
/// and verifies UID/GID/starttime consistency before and after. Honestly reports
/// [`LocalPeerAuthMechanism::SoPeerCredOnly`] (`is_pidfd_verified = false`) because raw
/// `SO_PEERPIDFD` syscalls are outside `#![forbid(unsafe_code)]`.
#[derive(Debug, Default, Clone, Copy)]
pub struct ProcfsPeerProvenanceInspector;

impl PeerPidfdVerifierPort for ProcfsPeerProvenanceInspector {
    fn resolve_provenance(&self, creds: PeerCredentials) -> Result<PeerCgroupProvenance, LocalUnixError> {
        let (cgroup_class_ref, systemd_unit_ref) = inspect_linux_procfs_peer_provenance(creds)?;
        Ok(PeerCgroupProvenance {
            cgroup_class_ref,
            systemd_unit_ref,
            auth_mechanism: molten_core::fabric_transport::LocalPeerAuthMechanism::SoPeerCredOnly,
            is_pidfd_verified: false,
        })
    }
}

/// Build a canonical [`LocalPeerCredentialObservation`] from raw kernel `SO_PEERCRED` fields and
/// a [`PeerPidfdVerifierPort`] without exposing raw file descriptors or ambient host paths.
///
/// # Errors
/// Returns [`LocalUnixError`] if `pid` is absent/zero, `socket_generation == 0`, or provenance
/// resolution fails.
// r[impl molten.fabric_transport.local_unix_peercred_transport]
pub fn build_local_peer_observation(
    creds: RawPeerCredentials,
    socket_generation: u64,
    provenance_port: &dyn PeerPidfdVerifierPort,
) -> Result<molten_core::fabric_transport::LocalPeerCredentialObservation, LocalUnixError> {
    let Some(resolved_pid) = creds.pid.filter(|&value| value > 0) else {
        return Err(LocalUnixError::Policy(molten_core::fabric_transport::LocalPeerCredIssue::InvalidObservationPid));
    };
    if socket_generation == 0 {
        return Err(LocalUnixError::Policy(molten_core::fabric_transport::LocalPeerCredIssue::InvalidSocketGeneration));
    }
    let provenance = provenance_port.resolve_provenance(PeerCredentials {
        uid: creds.uid,
        gid: creds.gid,
        pid: resolved_pid,
    })?;
    debug_assert!(resolved_pid > 0);
    debug_assert!(socket_generation > 0);
    Ok(molten_core::fabric_transport::LocalPeerCredentialObservation {
        schema: molten_core::fabric_transport::LOCAL_UNIX_PEERCRED_OBSERVATION_SCHEMA.to_owned(),
        uid: creds.uid,
        gid: creds.gid,
        pid: resolved_pid,
        cgroup_class_ref: provenance.cgroup_class_ref,
        systemd_unit_ref: provenance.systemd_unit_ref,
        socket_generation,
        auth_mechanism: provenance.auth_mechanism,
        is_pidfd_verified: provenance.is_pidfd_verified,
    })
}

/// Extract kernel `SO_PEERCRED` from a real `std::os::unix::net::UnixStream`, double-check it
/// across provenance resolution, and project into [`LocalPeerCredentialObservation`].
///
/// # Errors
/// Returns [`LocalUnixError`] if `SO_PEERCRED` fails, changes mid-inspection, or provenance
/// extraction denies.
// r[impl molten.fabric_transport.local_unix_peercred_transport]
#[cfg(unix)]
pub fn extract_unix_peer_observation(
    stream: &std::os::unix::net::UnixStream,
    socket_generation: u64,
    provenance_port: &dyn PeerPidfdVerifierPort,
) -> Result<molten_core::fabric_transport::LocalPeerCredentialObservation, LocalUnixError> {
    let cred_before = stream.peer_cred().map_err(|err| LocalUnixError::PeerCredLookupFailed(err.to_string()))?;
    let pid_before = cred_before.pid.and_then(|raw| u32::try_from(raw).ok());
    let obs = build_local_peer_observation(
        RawPeerCredentials {
            uid: cred_before.uid,
            gid: cred_before.gid,
            pid: pid_before,
        },
        socket_generation,
        provenance_port,
    )?;
    let cred_after = stream.peer_cred().map_err(|err| LocalUnixError::PeerCredLookupFailed(err.to_string()))?;
    if cred_after.uid != cred_before.uid || cred_after.gid != cred_before.gid || cred_after.pid != cred_before.pid {
        return Err(LocalUnixError::PidReuseRaceDetected {
            pid: obs.pid,
            detail: "SO_PEERCRED changed during provenance extraction",
        });
    }
    debug_assert_eq!(obs.uid, cred_after.uid);
    debug_assert_eq!(obs.gid, cred_after.gid);
    Ok(obs)
}

/// Validate that `socket_path`'s parent directory has no symlink ancestors before binding a local
/// `AF_UNIX` listener.
///
/// # Errors
/// Returns [`LocalUnixError::ListenerBindFailed`] if any parent component is a symlink or
/// non-directory.
pub fn validate_local_socket_parent_dir(socket_path: &std::path::Path) -> Result<(), LocalUnixError> {
    if let Some(parent) = socket_path.parent()
        && !parent.as_os_str().is_empty()
    {
        crate::scheduler::probe::validate_no_symlink_ancestors(parent, "local AF_UNIX socket dir")
            .map_err(|err| LocalUnixError::ListenerBindFailed(err.to_string()))?;
    }
    Ok(())
}

/// Synchronous capability-rooted Linux `AF_UNIX` listener enforcing
/// `molten.fabric.local-unix-peercred.v1` and blocking legacy loopback HTTP in `Enforce` mode.
#[cfg(unix)]
#[derive(Debug)]
pub struct LocalUnixPeerCredListener {
    listener: std::os::unix::net::UnixListener,
    policy: molten_core::fabric_transport::LocalPeerAdmissionPolicy,
}

#[cfg(unix)]
impl LocalUnixPeerCredListener {
    /// Validate binding policy and bind an `AF_UNIX` listener at `socket_path` with restrictive
    /// `0600` permissions.
    ///
    /// Attempting to bind [`LocalListenerBindingKind::LoopbackHttpLegacy`] in
    /// [`molten_core::fabric_transport::LocalTransportEnforcementMode::Enforce`] denies fail-closed
    /// with [`LocalPeerCredIssue::LoopbackHttpForbiddenInEnforce`] before creating any socket.
    ///
    /// # Errors
    /// Returns [`LocalUnixError`] on policy denial, invalid parent directory, or bind failure.
    // r[impl molten.fabric_transport.local_unix_peercred_transport]
    pub fn bind(
        socket_path: &std::path::Path,
        binding_kind: molten_core::fabric_transport::LocalListenerBindingKind,
        policy: molten_core::fabric_transport::LocalPeerAdmissionPolicy,
    ) -> Result<Self, LocalUnixError> {
        molten_core::fabric_transport::validate_local_listener_binding(binding_kind, policy.enforcement_mode)
            .map_err(LocalUnixError::Policy)?;
        if binding_kind != molten_core::fabric_transport::LocalListenerBindingKind::AfUnixPeerCred {
            return Err(LocalUnixError::ListenerBindFailed(String::from(
                "LocalUnixPeerCredListener only binds AF_UNIX sockets",
            )));
        }
        molten_core::fabric_transport::validate_local_peer_policy(&policy).map_err(LocalUnixError::Policy)?;
        validate_local_socket_parent_dir(socket_path)?;
        let listener = std::os::unix::net::UnixListener::bind(socket_path)
            .map_err(|err| LocalUnixError::ListenerBindFailed(err.to_string()))?;
        use std::os::unix::fs::PermissionsExt as _;
        let perms = std::fs::Permissions::from_mode(0o600);
        if let Err(err) = std::fs::set_permissions(socket_path, perms) {
            let cleanup_note = match std::fs::remove_file(socket_path) {
                Ok(()) => String::new(),
                Err(rm_err) if rm_err.kind() == std::io::ErrorKind::NotFound => String::new(),
                Err(rm_err) => format!("; cleanup unlink failed: {rm_err}"),
            };
            return Err(LocalUnixError::ListenerBindFailed(format!(
                "failed to restrict AF_UNIX socket mode to 0600: {err}{cleanup_note}"
            )));
        }
        debug_assert_eq!(binding_kind, molten_core::fabric_transport::LocalListenerBindingKind::AfUnixPeerCred);
        debug_assert!(socket_path.as_os_str().len() > 0);
        Ok(Self { listener, policy })
    }

    #[must_use]
    pub const fn policy(&self) -> &molten_core::fabric_transport::LocalPeerAdmissionPolicy {
        &self.policy
    }

    /// Accept one local `AF_UNIX` client, extract kernel `SO_PEERCRED` + provenance, and run pure
    /// `#![no_std]` admission against the presented [`LocalPeerCapabilityBinding`].
    ///
    /// # Errors
    /// Returns [`LocalUnixError`] fail-closed before returning the stream on any credential,
    /// generation, cgroup/unit, or capability binding mismatch.
    // r[impl molten.fabric_transport.local_unix_peercred_transport]
    pub fn accept_and_admit(
        &self,
        presented_socket_generation: u64,
        capability: &molten_core::fabric_transport::LocalPeerCapabilityBinding,
        provenance_port: &dyn PeerPidfdVerifierPort,
    ) -> Result<
        (std::os::unix::net::UnixStream, molten_core::fabric_transport::LocalPeerAdmissionReceipt),
        LocalUnixError,
    > {
        let (stream, _) = self.listener.accept().map_err(|err| LocalUnixError::AcceptFailed(err.to_string()))?;
        let observation = extract_unix_peer_observation(&stream, presented_socket_generation, provenance_port)?;
        let receipt = molten_core::fabric_transport::admit_local_unix_peer(&self.policy, &observation, capability)
            .map_err(LocalUnixError::Policy)?;
        Ok((stream, receipt))
    }
}

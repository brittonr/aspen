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

const MAX_PROC_FILE_BYTES: u64 = 8_192;

/// Typed fail-closed error returned by the host local `AF_UNIX` peer-credential listener/adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalUnixHostError {
    Policy(molten_core::fabric_transport::LocalPeerCredIssue),
    PeerCredLookupFailed(String),
    ProcfsProvenanceUnavailable(String),
    PidReuseRaceDetected { pid: u32, detail: &'static str },
    ListenerBindFailed(String),
    AcceptFailed(String),
}

impl core::fmt::Display for LocalUnixHostError {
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

impl core::error::Error for LocalUnixHostError {}

/// Verified cgroup and systemd unit provenance extracted for a connected local peer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerCgroupProvenance {
    pub cgroup_class_ref: String,
    pub systemd_unit_ref: String,
    pub auth_mechanism: molten_core::fabric_transport::LocalPeerAuthMechanism,
    pub is_pidfd_verified: bool,
}

/// Hexagonal port for resolving race-free `SO_PEERPIDFD` peer provenance (cgroup class and
/// systemd unit) given kernel `SO_PEERCRED` `(uid, gid, pid)`.
pub trait PeerPidfdVerifierPort: Send + Sync {
    fn resolve_provenance(&self, uid: u32, gid: u32, pid: u32) -> Result<PeerCgroupProvenance, LocalUnixHostError>;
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
    fn resolve_provenance(&self, uid: u32, gid: u32, pid: u32) -> Result<PeerCgroupProvenance, LocalUnixHostError> {
        let (cgroup_class_ref, systemd_unit_ref) = inspect_linux_procfs_peer_provenance(uid, gid, pid)?;
        Ok(PeerCgroupProvenance {
            cgroup_class_ref,
            systemd_unit_ref,
            auth_mechanism: molten_core::fabric_transport::LocalPeerAuthMechanism::SoPeerCredOnly,
            is_pidfd_verified: false,
        })
    }
}

/// Inspect `/proc/<pid>/{status,stat,cgroup}` on Linux with double-checked `(uid, gid, starttime)`
/// consistency to detect PID reuse races.
///
/// # Errors
/// Returns [`LocalUnixHostError`] if `pid == 0`, procfs files are missing/malformed, UID/GID do
/// not match kernel `SO_PEERCRED`, or the process starttime changes between reads.
// r[impl molten.fabric_transport.local_unix_peercred_transport]
pub fn inspect_linux_procfs_peer_provenance(
    expected_uid: u32,
    expected_gid: u32,
    pid: u32,
) -> Result<(String, String), LocalUnixHostError> {
    if pid == 0 {
        return Err(LocalUnixHostError::Policy(
            molten_core::fabric_transport::LocalPeerCredIssue::InvalidObservationPid,
        ));
    }
    let stat_path = std::path::PathBuf::from(format!("/proc/{pid}/stat"));
    let status_path = std::path::PathBuf::from(format!("/proc/{pid}/status"));
    let cgroup_path = std::path::PathBuf::from(format!("/proc/{pid}/cgroup"));

    let stat_before = crate::compute_agent::probe::read_bounded_text(&stat_path, MAX_PROC_FILE_BYTES)
        .ok_or_else(|| LocalUnixHostError::ProcfsProvenanceUnavailable(format!("missing {}", stat_path.display())))?;
    let start_before = parse_proc_stat_starttime(&stat_before)
        .ok_or_else(|| LocalUnixHostError::ProcfsProvenanceUnavailable(format!("malformed {}", stat_path.display())))?;

    let status_text = crate::compute_agent::probe::read_bounded_text(&status_path, MAX_PROC_FILE_BYTES)
        .ok_or_else(|| LocalUnixHostError::ProcfsProvenanceUnavailable(format!("missing {}", status_path.display())))?;
    verify_proc_status_uid_gid(&status_text, expected_uid, expected_gid, pid)?;

    let cgroup_text = crate::compute_agent::probe::read_bounded_text(&cgroup_path, MAX_PROC_FILE_BYTES)
        .ok_or_else(|| LocalUnixHostError::ProcfsProvenanceUnavailable(format!("missing {}", cgroup_path.display())))?;
    let (cgroup_class_ref, systemd_unit_ref) = parse_cgroup_v2_and_unit(&cgroup_text)?;

    let stat_after = crate::compute_agent::probe::read_bounded_text(&stat_path, MAX_PROC_FILE_BYTES).ok_or(
        LocalUnixHostError::PidReuseRaceDetected {
            pid,
            detail: "process exited during provenance inspection",
        },
    )?;
    let start_after = parse_proc_stat_starttime(&stat_after).ok_or(LocalUnixHostError::PidReuseRaceDetected {
        pid,
        detail: "malformed post-check /proc/<pid>/stat",
    })?;
    if start_before != start_after {
        return Err(LocalUnixHostError::PidReuseRaceDetected {
            pid,
            detail: "process starttime changed during provenance inspection",
        });
    }

    Ok((cgroup_class_ref, systemd_unit_ref))
}

/// Build a canonical [`LocalPeerCredentialObservation`] from raw kernel `SO_PEERCRED` fields and
/// a [`PeerPidfdVerifierPort`] without exposing raw file descriptors or ambient host paths.
///
/// # Errors
/// Returns [`LocalUnixHostError`] if `pid` is absent/zero, `socket_generation == 0`, or provenance
/// resolution fails.
// r[impl molten.fabric_transport.local_unix_peercred_transport]
pub fn build_local_peer_observation(
    uid: u32,
    gid: u32,
    pid: Option<u32>,
    socket_generation: u64,
    provenance_port: &dyn PeerPidfdVerifierPort,
) -> Result<molten_core::fabric_transport::LocalPeerCredentialObservation, LocalUnixHostError> {
    let resolved_pid = match pid {
        Some(value) if value > 0 => value,
        _ => {
            return Err(LocalUnixHostError::Policy(
                molten_core::fabric_transport::LocalPeerCredIssue::InvalidObservationPid,
            ));
        }
    };
    if socket_generation == 0 {
        return Err(LocalUnixHostError::Policy(
            molten_core::fabric_transport::LocalPeerCredIssue::InvalidSocketGeneration,
        ));
    }
    let provenance = provenance_port.resolve_provenance(uid, gid, resolved_pid)?;
    Ok(molten_core::fabric_transport::LocalPeerCredentialObservation {
        schema: molten_core::fabric_transport::LOCAL_UNIX_PEERCRED_OBSERVATION_SCHEMA.to_owned(),
        uid,
        gid,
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
/// Returns [`LocalUnixHostError`] if `SO_PEERCRED` fails, changes mid-inspection, or provenance
/// extraction denies.
// r[impl molten.fabric_transport.local_unix_peercred_transport]
#[cfg(unix)]
pub fn extract_unix_peer_observation(
    stream: &std::os::unix::net::UnixStream,
    socket_generation: u64,
    provenance_port: &dyn PeerPidfdVerifierPort,
) -> Result<molten_core::fabric_transport::LocalPeerCredentialObservation, LocalUnixHostError> {
    let cred_before = stream.peer_cred().map_err(|err| LocalUnixHostError::PeerCredLookupFailed(err.to_string()))?;
    let pid_before = cred_before.pid.and_then(|raw| u32::try_from(raw).ok());
    let obs =
        build_local_peer_observation(cred_before.uid, cred_before.gid, pid_before, socket_generation, provenance_port)?;
    let cred_after = stream.peer_cred().map_err(|err| LocalUnixHostError::PeerCredLookupFailed(err.to_string()))?;
    if cred_after.uid != cred_before.uid || cred_after.gid != cred_before.gid || cred_after.pid != cred_before.pid {
        return Err(LocalUnixHostError::PidReuseRaceDetected {
            pid: obs.pid,
            detail: "SO_PEERCRED changed during provenance extraction",
        });
    }
    Ok(obs)
}

/// Validate that `socket_path`'s parent directory has no symlink ancestors before binding a local
/// `AF_UNIX` listener.
///
/// # Errors
/// Returns [`LocalUnixHostError::ListenerBindFailed`] if any parent component is a symlink or
/// non-directory.
pub fn validate_local_socket_parent_dir(socket_path: &std::path::Path) -> Result<(), LocalUnixHostError> {
    if let Some(parent) = socket_path.parent()
        && !parent.as_os_str().is_empty()
    {
        crate::compute_agent::probe::validate_no_symlink_ancestors(parent, "local AF_UNIX socket dir")
            .map_err(|err| LocalUnixHostError::ListenerBindFailed(err.to_string()))?;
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
    /// Returns [`LocalUnixHostError`] on policy denial, invalid parent directory, or bind failure.
    // r[impl molten.fabric_transport.local_unix_peercred_transport]
    pub fn bind(
        socket_path: &std::path::Path,
        binding_kind: molten_core::fabric_transport::LocalListenerBindingKind,
        policy: molten_core::fabric_transport::LocalPeerAdmissionPolicy,
    ) -> Result<Self, LocalUnixHostError> {
        molten_core::fabric_transport::validate_local_listener_binding(binding_kind, policy.enforcement_mode)
            .map_err(LocalUnixHostError::Policy)?;
        if binding_kind != molten_core::fabric_transport::LocalListenerBindingKind::AfUnixPeerCred {
            return Err(LocalUnixHostError::ListenerBindFailed(String::from(
                "LocalUnixPeerCredListener only binds AF_UNIX sockets",
            )));
        }
        molten_core::fabric_transport::validate_local_peer_policy(&policy).map_err(LocalUnixHostError::Policy)?;
        validate_local_socket_parent_dir(socket_path)?;
        let listener = std::os::unix::net::UnixListener::bind(socket_path)
            .map_err(|err| LocalUnixHostError::ListenerBindFailed(err.to_string()))?;
        use std::os::unix::fs::PermissionsExt as _;
        let perms = std::fs::Permissions::from_mode(0o600);
        if let Err(err) = std::fs::set_permissions(socket_path, perms) {
            let cleanup_note = match std::fs::remove_file(socket_path) {
                Ok(()) => String::new(),
                Err(rm_err) if rm_err.kind() == std::io::ErrorKind::NotFound => String::new(),
                Err(rm_err) => format!("; cleanup unlink failed: {rm_err}"),
            };
            return Err(LocalUnixHostError::ListenerBindFailed(format!(
                "failed to restrict AF_UNIX socket mode to 0600: {err}{cleanup_note}"
            )));
        }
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
    /// Returns [`LocalUnixHostError`] fail-closed before returning the stream on any credential,
    /// generation, cgroup/unit, or capability binding mismatch.
    // r[impl molten.fabric_transport.local_unix_peercred_transport]
    pub fn accept_and_admit(
        &self,
        presented_socket_generation: u64,
        capability: &molten_core::fabric_transport::LocalPeerCapabilityBinding,
        provenance_port: &dyn PeerPidfdVerifierPort,
    ) -> Result<
        (std::os::unix::net::UnixStream, molten_core::fabric_transport::LocalPeerAdmissionReceipt),
        LocalUnixHostError,
    > {
        let (stream, _) = self.listener.accept().map_err(|err| LocalUnixHostError::AcceptFailed(err.to_string()))?;
        let observation = extract_unix_peer_observation(&stream, presented_socket_generation, provenance_port)?;
        let receipt = molten_core::fabric_transport::admit_local_unix_peer(&self.policy, &observation, capability)
            .map_err(LocalUnixHostError::Policy)?;
        Ok((stream, receipt))
    }
}

/// Parse Linux `/proc/<pid>/cgroup` (cgroup v2 `0::/<path>` or v1 fallback) into a canonical
/// `(cgroup_class_ref, systemd_unit_ref)` pair compatible with `molten-core`'s
/// `LocalPeerCredentialObservation` validation rules.
///
/// # Errors
/// Returns [`LocalUnixHostError::Policy`] if the cgroup text contains path traversal or no valid
/// hierarchy line.
pub fn parse_cgroup_v2_and_unit(cgroup_text: &str) -> Result<(String, String), LocalUnixHostError> {
    let mut selected_path: Option<&str> = None;
    for line in cgroup_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.splitn(3, ':');
        let hierarchy = parts.next().unwrap_or_default();
        let _controllers = parts.next().unwrap_or_default();
        let Some(raw_path) = parts.next() else {
            continue;
        };
        if hierarchy == "0" {
            selected_path = Some(raw_path);
            break;
        }
        if selected_path.is_none() {
            selected_path = Some(raw_path);
        }
    }

    let raw_path = selected_path
        .ok_or(LocalUnixHostError::Policy(molten_core::fabric_transport::LocalPeerCredIssue::InvalidCgroupClass))?;
    if raw_path.contains("..") || raw_path.contains("//") {
        return Err(LocalUnixHostError::Policy(molten_core::fabric_transport::LocalPeerCredIssue::InvalidCgroupClass));
    }
    let normalized = raw_path.trim_matches('/');
    let cgroup_class_ref = if normalized.is_empty() {
        String::from("root.slice")
    } else {
        normalized.to_owned()
    };

    let systemd_unit_ref = extract_systemd_unit_from_cgroup(&cgroup_class_ref);
    Ok((cgroup_class_ref, systemd_unit_ref))
}

fn extract_systemd_unit_from_cgroup(cgroup_class_ref: &str) -> String {
    // Prefer the most specific systemd unit component (*.service, *.scope, *.slice).
    for segment in cgroup_class_ref.rsplit('/') {
        if (segment.ends_with(".service") || segment.ends_with(".scope") || segment.ends_with(".slice"))
            && is_clean_unit_token(segment)
        {
            return segment.to_owned();
        }
    }
    // Fall back to the final sanitized path segment if no standard systemd suffix exists.
    if let Some(last) = cgroup_class_ref.rsplit('/').next()
        && is_clean_unit_token(last)
    {
        return last.to_owned();
    }
    String::from("init.scope")
}

fn is_clean_unit_token(segment: &str) -> bool {
    !segment.is_empty()
        && segment.len() <= 256
        && !segment.contains("..")
        && segment.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'@'))
}

fn parse_proc_stat_starttime(stat_text: &str) -> Option<u64> {
    // In `/proc/<pid>/stat`, field 2 (`comm`) may contain spaces/parentheses, so split after the
    // LAST `)`. Field 3 is index 0 after `)`, so field 22 (`starttime`) is index 19.
    let after_comm = stat_text.rsplit_once(") ")?.1;
    let starttime_token = after_comm.split_whitespace().nth(19)?;
    starttime_token.parse::<u64>().ok()
}

fn verify_proc_status_uid_gid(
    status_text: &str,
    expected_uid: u32,
    expected_gid: u32,
    pid: u32,
) -> Result<(), LocalUnixHostError> {
    let mut has_found_uid = false;
    let mut has_found_gid = false;
    for line in status_text.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            let mut cols = rest.split_whitespace();
            let real_uid = cols.next().and_then(|s| s.parse::<u32>().ok());
            let eff_uid = cols.next().and_then(|s| s.parse::<u32>().ok());
            if real_uid != Some(expected_uid) && eff_uid != Some(expected_uid) {
                return Err(LocalUnixHostError::PidReuseRaceDetected {
                    pid,
                    detail: "procfs status UID does not match SO_PEERCRED UID",
                });
            }
            has_found_uid = true;
        } else if let Some(rest) = line.strip_prefix("Gid:") {
            let mut cols = rest.split_whitespace();
            let real_gid = cols.next().and_then(|s| s.parse::<u32>().ok());
            let eff_gid = cols.next().and_then(|s| s.parse::<u32>().ok());
            if real_gid != Some(expected_gid) && eff_gid != Some(expected_gid) {
                return Err(LocalUnixHostError::PidReuseRaceDetected {
                    pid,
                    detail: "procfs status GID does not match SO_PEERCRED GID",
                });
            }
            has_found_gid = true;
        }
    }
    if !has_found_uid || !has_found_gid {
        return Err(LocalUnixHostError::ProcfsProvenanceUnavailable(format!(
            "incomplete Uid/Gid fields in /proc/{pid}/status"
        )));
    }
    Ok(())
}

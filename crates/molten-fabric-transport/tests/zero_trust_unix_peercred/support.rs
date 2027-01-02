//! Shared test ports and policy fixtures for `zero_trust_unix_peercred` integration tests.

use molten_node_host::zero_trust::unix_peercred::PeerPidfdVerifierPort;

pub(crate) const CAP_PROOF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";

static TEST_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub(crate) fn unique_socket_path(
    base_dir: &std::path::Path,
    label: &str,
) -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    let seq = TEST_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = base_dir.join(format!("molten-zt-unix-{label}-{}-{seq}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("remove stale socket temp dir: {e}"))?;
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("create socket temp dir: {e}"))?;
    let sock = dir.join("fabric.sock");
    Ok((dir, sock))
}

pub(crate) fn current_process_peercred_and_provenance() -> Result<(u32, u32, String, String), String> {
    let (a, b) = tokio::net::UnixStream::pair().map_err(|e| format!("tokio unix stream pair: {e}"))?;
    let cred = a.peer_cred().map_err(|e| format!("kernel SO_PEERCRED: {e}"))?;
    drop(b);
    let pid = std::process::id();
    let creds = molten_node_host::zero_trust::unix_peercred::PeerCredentials {
        uid: cred.uid(),
        gid: cred.gid(),
        pid,
    };
    let (cgroup, unit) = molten_node_host::zero_trust::unix_peercred::inspect_linux_procfs_peer_provenance(creds)
        .map_err(|e| format!("live /proc/<pid>/cgroup and /proc/<pid>/status provenance: {e}"))?;
    Ok((cred.uid(), cred.gid(), cgroup, unit))
}

pub(crate) struct VerifiedTestPidfdPort;

impl PeerPidfdVerifierPort for VerifiedTestPidfdPort {
    fn resolve_provenance(
        &self,
        creds: molten_node_host::zero_trust::unix_peercred::PeerCredentials,
    ) -> Result<
        molten_node_host::zero_trust::unix_peercred::PeerCgroupProvenance,
        molten_node_host::zero_trust::unix_peercred::LocalUnixError,
    > {
        let (cgroup_class_ref, systemd_unit_ref) =
            molten_node_host::zero_trust::unix_peercred::inspect_linux_procfs_peer_provenance(creds)?;
        Ok(molten_node_host::zero_trust::unix_peercred::PeerCgroupProvenance {
            cgroup_class_ref,
            systemd_unit_ref,
            auth_mechanism: molten_core::fabric_transport::LocalPeerAuthMechanism::SoPeerCredAndPidfd,
            is_pidfd_verified: true,
        })
    }
}

pub(crate) struct PidRaceDetectingPort;

impl PeerPidfdVerifierPort for PidRaceDetectingPort {
    fn resolve_provenance(
        &self,
        creds: molten_node_host::zero_trust::unix_peercred::PeerCredentials,
    ) -> Result<
        molten_node_host::zero_trust::unix_peercred::PeerCgroupProvenance,
        molten_node_host::zero_trust::unix_peercred::LocalUnixError,
    > {
        Err(molten_node_host::zero_trust::unix_peercred::LocalUnixError::PidReuseRaceDetected {
            pid: creds.pid,
            detail: "simulated pidfd mismatch (PID reused before accept inspection)",
        })
    }
}

pub(crate) struct PeerPolicySpec<'a> {
    pub(crate) uid: u32,
    pub(crate) cgroup: &'a str,
    pub(crate) unit: &'a str,
    pub(crate) generation: u64,
}

pub(crate) fn base_policy(spec: PeerPolicySpec<'_>) -> molten_core::fabric_transport::LocalPeerAdmissionPolicy {
    molten_core::fabric_transport::LocalPeerAdmissionPolicy {
        profile_id: molten_core::fabric_transport::LOCAL_UNIX_PEERCRED_PROFILE.to_owned(),
        allowed_uids: vec![spec.uid],
        allowed_cgroup_prefixes: vec![spec.cgroup.to_owned()],
        allowed_units: vec![spec.unit.to_owned()],
        expected_socket_generation: spec.generation,
        requires_pidfd_verification: true,
        enforcement_mode: molten_core::fabric_transport::LocalTransportEnforcementMode::Enforce,
    }
}

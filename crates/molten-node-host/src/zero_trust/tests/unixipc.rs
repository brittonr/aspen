//! Linux `AF_UNIX` `SO_PEERCRED` / `SO_PEERPIDFD` host adapter tests.

#[cfg(unix)]
use super::super::*;

#[cfg(unix)]
struct VerifiedLiveProcfsPidfdPort;

#[cfg(unix)]
impl PeerPidfdVerifierPort for VerifiedLiveProcfsPidfdPort {
    fn resolve_provenance(&self, creds: PeerCredentials) -> Result<PeerCgroupProvenance, LocalUnixError> {
        let (cgroup_class_ref, systemd_unit_ref) = inspect_linux_procfs_peer_provenance(creds)?;
        Ok(PeerCgroupProvenance {
            cgroup_class_ref,
            systemd_unit_ref,
            auth_mechanism: molten_core::fabric_transport::LocalPeerAuthMechanism::SoPeerCredAndPidfd,
            is_pidfd_verified: true,
        })
    }
}

#[cfg(unix)]
fn expect_unix_peercred_denial(
    sock_path: &std::path::Path,
    admit: impl FnOnce() -> Result<
        (std::os::unix::net::UnixStream, molten_core::fabric_transport::LocalPeerAdmissionReceipt),
        LocalUnixError,
    >,
    expected_issue: molten_core::fabric_transport::LocalPeerCredIssue,
) {
    let client_path = sock_path.to_path_buf();
    let client_thread = std::thread::spawn(move || std::os::unix::net::UnixStream::connect(client_path));
    let err = admit().expect_err("expected AF_UNIX peercred denial");
    let _client_stream = client_thread.join().expect("join client").expect("client connect");
    assert_eq!(err, LocalUnixError::Policy(expected_issue));
}

#[cfg(unix)]
fn self_peer_policy() -> (u32, String, molten_core::fabric_transport::LocalPeerAdmissionPolicy) {
    let pid = std::process::id();
    let (self_uid, self_gid) = {
        let (a, b) = std::os::unix::net::UnixStream::pair().expect("unix pair");
        let cred = a.peer_cred().expect("peer_cred on unix pair");
        drop(b);
        (cred.uid, cred.gid)
    };
    let (cgroup, unit) = inspect_linux_procfs_peer_provenance(PeerCredentials {
        uid: self_uid,
        gid: self_gid,
        pid,
    })
    .expect("live procfs provenance on current process");
    let policy = molten_core::fabric_transport::LocalPeerAdmissionPolicy {
        profile_id: molten_core::fabric_transport::LOCAL_UNIX_PEERCRED_PROFILE.to_owned(),
        allowed_uids: vec![self_uid],
        allowed_cgroup_prefixes: vec![cgroup],
        allowed_units: vec![unit.clone()],
        expected_socket_generation: 3,
        requires_pidfd_verification: true,
        enforcement_mode: molten_core::fabric_transport::LocalTransportEnforcementMode::Enforce,
    };
    assert!(pid > 0);
    assert!(!unit.is_empty());
    (self_uid, unit, policy)
}

// r[verify molten.fabric_transport.local_unix_peercred_transport]
#[cfg(unix)]
#[test]
fn af_unix_listener_admits_real_peercred_and_rejects_loopback_and_unverified_pidfd() {
    let temp = cap_tempfile::tempdir(cap_std::ambient_authority()).expect("tempdir");
    let (self_uid, unit, policy) = self_peer_policy();
    let sock_dir = std::env::temp_dir().join(format!(
        "molten-host-unix-test-{}-{}",
        std::process::id(),
        temp.open_dir(".").is_ok()
    ));
    std::fs::create_dir_all(&sock_dir).expect("create sock dir");
    let sock_path = sock_dir.join("control.sock");
    if let Err(err) = std::fs::remove_file(&sock_path) {
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound, "remove stale socket: {err}");
    }

    let loopback_err = LocalUnixPeerCredListener::bind(
        &sock_path,
        molten_core::fabric_transport::LocalListenerBindingKind::LoopbackHttpLegacy,
        policy.clone(),
    )
    .expect_err("loopback HTTP forbidden in Enforce");
    assert_eq!(
        loopback_err,
        LocalUnixError::Policy(molten_core::fabric_transport::LocalPeerCredIssue::LoopbackHttpForbiddenInEnforce)
    );

    let listener = LocalUnixPeerCredListener::bind(
        &sock_path,
        molten_core::fabric_transport::LocalListenerBindingKind::AfUnixPeerCred,
        policy,
    )
    .expect("bind AF_UNIX listener");
    let client_path = sock_path.clone();
    let client_thread = std::thread::spawn(move || std::os::unix::net::UnixStream::connect(client_path));

    let capability = molten_core::fabric_transport::LocalPeerCapabilityBinding {
        capability_proof_ref: super::REF_A.to_owned(),
        holder_uid: self_uid,
        holder_unit_ref: unit.clone(),
        requested_port: String::from("molten.fabric.control.v1"),
    };
    let (_server_stream, receipt) = listener
        .accept_and_admit(3, &capability, &VerifiedLiveProcfsPidfdPort)
        .expect("verified live AF_UNIX peer admits");
    let _client_stream = client_thread.join().expect("join client").expect("client connect");
    assert_eq!(receipt.verified_uid, self_uid);
    assert_eq!(receipt.systemd_unit_ref, unit);
    assert_eq!(receipt.socket_generation, 3);

    expect_unix_peercred_denial(
        &sock_path,
        || listener.accept_and_admit(3, &capability, &ProcfsPeerProvenanceInspector),
        molten_core::fabric_transport::LocalPeerCredIssue::MissingPidfdVerification,
    );
    expect_unix_peercred_denial(
        &sock_path,
        || listener.accept_and_admit(2, &capability, &VerifiedLiveProcfsPidfdPort),
        molten_core::fabric_transport::LocalPeerCredIssue::StaleSocketGeneration,
    );
    std::fs::remove_dir_all(&sock_dir).expect("cleanup sock dir");
}

//! Live loopback Linux `AF_UNIX` `SO_PEERCRED` / `SO_PEERPIDFD` positive & planted-negative
//! integration tests (`Zero-Trust t2`).
// r[verify molten.fabric_transport.local_unix_peercred_transport]

#![cfg(unix)]

use molten_node_host::zero_trust::unix_peercred::PeerPidfdVerifierPort;
use tokio::io::AsyncReadExt as _;
use tokio::io::AsyncWriteExt as _;

const CAP_PROOF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";

static TEST_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn unique_socket_path(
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

fn current_process_peercred_and_provenance() -> Result<(u32, u32, String, String), String> {
    let (a, b) = tokio::net::UnixStream::pair().map_err(|e| format!("tokio unix stream pair: {e}"))?;
    let cred = a.peer_cred().map_err(|e| format!("kernel SO_PEERCRED: {e}"))?;
    drop(b);
    let pid = std::process::id();
    let (cgroup, unit) =
        molten_node_host::zero_trust::unix_peercred::inspect_linux_procfs_peer_provenance(cred.uid(), cred.gid(), pid)
            .map_err(|e| format!("live /proc/<pid>/cgroup and /proc/<pid>/status provenance: {e}"))?;
    Ok((cred.uid(), cred.gid(), cgroup, unit))
}

struct VerifiedTestPidfdPort;

impl PeerPidfdVerifierPort for VerifiedTestPidfdPort {
    fn resolve_provenance(
        &self,
        uid: u32,
        gid: u32,
        pid: u32,
    ) -> Result<
        molten_node_host::zero_trust::unix_peercred::PeerCgroupProvenance,
        molten_node_host::zero_trust::unix_peercred::LocalUnixHostError,
    > {
        let (cgroup_class_ref, systemd_unit_ref) =
            molten_node_host::zero_trust::unix_peercred::inspect_linux_procfs_peer_provenance(uid, gid, pid)?;
        Ok(molten_node_host::zero_trust::unix_peercred::PeerCgroupProvenance {
            cgroup_class_ref,
            systemd_unit_ref,
            auth_mechanism: molten_core::fabric_transport::LocalPeerAuthMechanism::SoPeerCredAndPidfd,
            is_pidfd_verified: true,
        })
    }
}

struct PidRaceDetectingPort;

impl PeerPidfdVerifierPort for PidRaceDetectingPort {
    fn resolve_provenance(
        &self,
        _uid: u32,
        _gid: u32,
        pid: u32,
    ) -> Result<
        molten_node_host::zero_trust::unix_peercred::PeerCgroupProvenance,
        molten_node_host::zero_trust::unix_peercred::LocalUnixHostError,
    > {
        Err(molten_node_host::zero_trust::unix_peercred::LocalUnixHostError::PidReuseRaceDetected {
            pid,
            detail: "simulated pidfd mismatch (PID reused before accept inspection)",
        })
    }
}

fn base_policy(
    uid: u32,
    cgroup: &str,
    unit: &str,
    generation: u64,
) -> molten_core::fabric_transport::LocalPeerAdmissionPolicy {
    molten_core::fabric_transport::LocalPeerAdmissionPolicy {
        profile_id: molten_core::fabric_transport::LOCAL_UNIX_PEERCRED_PROFILE.to_owned(),
        allowed_uids: vec![uid],
        allowed_cgroup_prefixes: vec![cgroup.to_owned()],
        allowed_units: vec![unit.to_owned()],
        expected_socket_generation: generation,
        requires_pidfd_verification: true,
        enforcement_mode: molten_core::fabric_transport::LocalTransportEnforcementMode::Enforce,
    }
}

// r[verify molten.fabric_transport.local_unix_peercred_transport]
#[tokio::test]
async fn live_af_unix_peercred_admits_valid_local_peer_and_exchanges_frames() {
    let (uid, _gid, cgroup, unit) = current_process_peercred_and_provenance().expect("peercred provenance");
    let (dir, sock) = unique_socket_path(&std::env::temp_dir(), "positive").expect("unique socket path");
    let policy = base_policy(uid, &cgroup, &unit, 11);

    let server = std::sync::Arc::new(
        molten_fabric_transport::unix_peercred::LocalUnixPeerCredServer::bind(
            &sock,
            molten_core::fabric_transport::LocalListenerBindingKind::AfUnixPeerCred,
            policy,
        )
        .expect("bind AF_UNIX server"),
    );

    let server_clone = std::sync::Arc::clone(&server);
    let srv_task = tokio::spawn(async move {
        let mut admitted =
            server_clone.accept_admitted(&VerifiedTestPidfdPort).await.expect("valid local peer must admit");
        let mut buf = [0_u8; 4];
        admitted.stream.read_exact(&mut buf).await.expect("read ping");
        assert_eq!(&buf, b"ping");
        admitted.stream.write_all(b"pong").await.expect("write pong");
        admitted.admission
    });

    let handshake = molten_transport_fabric::unix_peercred::LocalUnixHandshakeFrame {
        socket_generation: 11,
        capability: molten_core::fabric_transport::LocalPeerCapabilityBinding {
            capability_proof_ref: CAP_PROOF.to_owned(),
            holder_uid: uid,
            holder_unit_ref: unit.clone(),
            requested_port: String::from("molten.fabric.control.v1"),
        },
    };
    let (mut client_stream, receipt_ref) =
        molten_fabric_transport::unix_peercred::LocalUnixPeerCredClient::connect_and_handshake(&sock, &handshake)
            .await
            .expect("client handshake succeeds");
    assert!(receipt_ref.starts_with("blake3:"));
    client_stream.write_all(b"ping").await.expect("write ping");
    let mut reply = [0_u8; 4];
    client_stream.read_exact(&mut reply).await.expect("read pong");
    assert_eq!(&reply, b"pong");

    let admission = srv_task.await.expect("join server task");
    assert_eq!(admission.receipt.verified_uid, uid);
    assert_eq!(admission.receipt.systemd_unit_ref, unit);
    assert_eq!(admission.receipt.receipt_ref, receipt_ref);
    assert_eq!(admission.receipt.socket_generation, 11);

    std::fs::remove_dir_all(&dir).expect("clean up positive socket temp dir");
}

// r[verify molten.fabric_transport.local_unix_peercred_transport]
#[tokio::test]
async fn live_af_unix_peercred_planted_negatives_deny_with_exact_typed_errors() {
    let (uid, _gid, cgroup, unit) = current_process_peercred_and_provenance().expect("peercred provenance");
    let (dir, sock) = unique_socket_path(&std::env::temp_dir(), "negatives").expect("unique socket path");

    // 1. Loopback HTTP listener bind in Enforce mode MUST deny with exact
    //    LoopbackHttpForbiddenInEnforce.
    let enforce_policy = base_policy(uid, &cgroup, &unit, 5);
    let loopback_err = molten_fabric_transport::unix_peercred::LocalUnixPeerCredServer::bind(
        &sock,
        molten_core::fabric_transport::LocalListenerBindingKind::LoopbackHttpLegacy,
        enforce_policy.clone(),
    )
    .expect_err("loopback HTTP must deny in Enforce");
    assert_eq!(
        loopback_err.policy_issue(),
        Some(molten_core::fabric_transport::LocalPeerCredIssue::LoopbackHttpForbiddenInEnforce)
    );

    // 2. Cross-UID impersonation (policy admits only uid + 1) -> UidNotAdmitted!
    let other_uid_policy = base_policy(uid.wrapping_add(1), &cgroup, &unit, 5);
    let cross_uid_server = std::sync::Arc::new(
        molten_fabric_transport::unix_peercred::LocalUnixPeerCredServer::bind(
            &sock,
            molten_core::fabric_transport::LocalListenerBindingKind::AfUnixPeerCred,
            other_uid_policy,
        )
        .expect("bind cross-uid server"),
    );
    let cross_srv = std::sync::Arc::clone(&cross_uid_server);
    let cross_task = tokio::spawn(async move { cross_srv.accept_admitted(&VerifiedTestPidfdPort).await });
    let impersonated_hs = molten_transport_fabric::unix_peercred::LocalUnixHandshakeFrame {
        socket_generation: 5,
        capability: molten_core::fabric_transport::LocalPeerCapabilityBinding {
            capability_proof_ref: CAP_PROOF.to_owned(),
            holder_uid: uid.wrapping_add(1),
            holder_unit_ref: unit.clone(),
            requested_port: String::from("molten.fabric.control.v1"),
        },
    };
    let _client_err =
        molten_fabric_transport::unix_peercred::LocalUnixPeerCredClient::connect_and_handshake(&sock, &impersonated_hs)
            .await
            .expect_err("cross-UID client must be denied");
    let srv_err = cross_task.await.expect("join cross-uid server").expect_err("server must reject cross-UID peer");
    assert_eq!(srv_err.policy_issue(), Some(molten_core::fabric_transport::LocalPeerCredIssue::UidNotAdmitted));
    drop(cross_uid_server);
    std::fs::remove_file(&sock).expect("remove cross-uid socket file");

    // 3. Shared server for capability, generation, pidfd-missing, and PID-race planted negatives.
    let server = std::sync::Arc::new(
        molten_fabric_transport::unix_peercred::LocalUnixPeerCredServer::bind(
            &sock,
            molten_core::fabric_transport::LocalListenerBindingKind::AfUnixPeerCred,
            enforce_policy,
        )
        .expect("bind enforce server"),
    );

    // 3a. Missing / malformed capability proofset -> MissingCapabilityProof.
    let s1 = std::sync::Arc::clone(&server);
    let t1 = tokio::spawn(async move { s1.accept_admitted(&VerifiedTestPidfdPort).await });
    let bad_cap_hs = molten_transport_fabric::unix_peercred::LocalUnixHandshakeFrame {
        socket_generation: 5,
        capability: molten_core::fabric_transport::LocalPeerCapabilityBinding {
            capability_proof_ref: String::from("not-a-blake3-proof"),
            holder_uid: uid,
            holder_unit_ref: unit.clone(),
            requested_port: String::from("molten.fabric.control.v1"),
        },
    };
    let _bad_cap_client_err =
        molten_fabric_transport::unix_peercred::LocalUnixPeerCredClient::connect_and_handshake(&sock, &bad_cap_hs)
            .await
            .expect_err("bad capability client must be denied");
    let err1 = t1.await.expect("join t1").expect_err("missing cap proof must deny");
    assert_eq!(err1.policy_issue(), Some(molten_core::fabric_transport::LocalPeerCredIssue::MissingCapabilityProof));

    // 3b. Stale socket generation -> StaleSocketGeneration.
    let s2 = std::sync::Arc::clone(&server);
    let t2 = tokio::spawn(async move { s2.accept_admitted(&VerifiedTestPidfdPort).await });
    let stale_hs = molten_transport_fabric::unix_peercred::LocalUnixHandshakeFrame {
        socket_generation: 4,
        capability: molten_core::fabric_transport::LocalPeerCapabilityBinding {
            capability_proof_ref: CAP_PROOF.to_owned(),
            holder_uid: uid,
            holder_unit_ref: unit.clone(),
            requested_port: String::from("molten.fabric.control.v1"),
        },
    };
    let _stale_client_err =
        molten_fabric_transport::unix_peercred::LocalUnixPeerCredClient::connect_and_handshake(&sock, &stale_hs)
            .await
            .expect_err("stale generation client must be denied");
    let err2 = t2.await.expect("join t2").expect_err("stale generation must deny");
    assert_eq!(err2.policy_issue(), Some(molten_core::fabric_transport::LocalPeerCredIssue::StaleSocketGeneration));

    // 3c. Unverified pidfd (SoPeerCredOnly) when requires_pidfd_verification = true ->
    // MissingPidfdVerification.
    let s3 = std::sync::Arc::clone(&server);
    let t3 = tokio::spawn(async move {
        s3.accept_admitted(&molten_node_host::zero_trust::unix_peercred::ProcfsPeerProvenanceInspector)
            .await
    });
    let valid_hs = molten_transport_fabric::unix_peercred::LocalUnixHandshakeFrame {
        socket_generation: 5,
        capability: molten_core::fabric_transport::LocalPeerCapabilityBinding {
            capability_proof_ref: CAP_PROOF.to_owned(),
            holder_uid: uid,
            holder_unit_ref: unit.clone(),
            requested_port: String::from("molten.fabric.control.v1"),
        },
    };
    let _unverified_pidfd_client_err =
        molten_fabric_transport::unix_peercred::LocalUnixPeerCredClient::connect_and_handshake(&sock, &valid_hs)
            .await
            .expect_err("unverified pidfd client must be denied");
    let err3 = t3.await.expect("join t3").expect_err("SoPeerCredOnly must deny");
    assert_eq!(
        err3.policy_issue(),
        Some(molten_core::fabric_transport::LocalPeerCredIssue::MissingPidfdVerification)
    );

    // 3d. PID reuse race detected -> LocalUnixTransportError::Host(PidReuseRaceDetected).
    let s4 = std::sync::Arc::clone(&server);
    let t4 = tokio::spawn(async move { s4.accept_admitted(&PidRaceDetectingPort).await });
    let _pid_race_client_err =
        molten_fabric_transport::unix_peercred::LocalUnixPeerCredClient::connect_and_handshake(&sock, &valid_hs)
            .await
            .expect_err("PID reuse race client must be denied");
    let err4 = t4.await.expect("join t4").expect_err("PID race must deny");
    assert!(matches!(
        err4,
        molten_fabric_transport::unix_peercred::LocalUnixTransportError::Host(
            molten_node_host::zero_trust::unix_peercred::LocalUnixHostError::PidReuseRaceDetected { .. }
        )
    ));

    std::fs::remove_dir_all(&dir).expect("clean up negatives socket temp dir");
}

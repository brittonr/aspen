//! Live loopback Linux `AF_UNIX` `SO_PEERCRED` / `SO_PEERPIDFD` positive & planted-negative
//! integration tests (`Zero-Trust t2`).
// r[verify molten.fabric_transport.local_unix_peercred_transport]

#![cfg(unix)]

mod support;

use tokio::io::AsyncReadExt as _;
use tokio::io::AsyncWriteExt as _;

// r[verify molten.fabric_transport.local_unix_peercred_transport]
#[tokio::test]
async fn live_af_unix_peercred_admits_valid_local_peer_and_exchanges_frames() {
    let (uid, _gid, cgroup, unit) = support::current_process_peercred_and_provenance().expect("peercred provenance");
    let (dir, sock) = support::unique_socket_path(&std::env::temp_dir(), "positive").expect("unique socket path");
    let policy = support::base_policy(support::PeerPolicySpec {
        uid,
        cgroup: &cgroup,
        unit: &unit,
        generation: 11,
    });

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
        let mut admitted = server_clone
            .accept_admitted(&support::VerifiedTestPidfdPort)
            .await
            .expect("valid local peer must admit");
        let mut buf = [0_u8; 4];
        admitted.stream.read_exact(&mut buf).await.expect("read ping");
        assert_eq!(&buf, b"ping");
        admitted.stream.write_all(b"pong").await.expect("write pong");
        admitted.admission
    });

    let handshake = molten_transport_fabric::unix_peercred::LocalUnixHandshakeFrame {
        socket_generation: 11,
        capability: molten_core::fabric_transport::LocalPeerCapabilityBinding {
            capability_proof_ref: support::CAP_PROOF.to_owned(),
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

struct ProvenanceSpec<'a> {
    uid: u32,
    cgroup: &'a str,
    unit: &'a str,
}

async fn verify_loopback_and_cross_uid_denials(
    sock: &std::path::Path,
    peer: ProvenanceSpec<'_>,
) -> Result<molten_core::fabric_transport::LocalPeerAdmissionPolicy, String> {
    let enforce_policy = support::base_policy(support::PeerPolicySpec {
        uid: peer.uid,
        cgroup: peer.cgroup,
        unit: peer.unit,
        generation: 5,
    });
    let loopback_err = match molten_fabric_transport::unix_peercred::LocalUnixPeerCredServer::bind(
        sock,
        molten_core::fabric_transport::LocalListenerBindingKind::LoopbackHttpLegacy,
        enforce_policy.clone(),
    ) {
        Ok(_) => return Err(String::from("loopback HTTP must deny in Enforce")),
        Err(err) => err,
    };
    assert_eq!(
        loopback_err.policy_issue(),
        Some(molten_core::fabric_transport::LocalPeerCredIssue::LoopbackHttpForbiddenInEnforce)
    );

    let other_uid_policy = support::base_policy(support::PeerPolicySpec {
        uid: peer.uid.wrapping_add(1),
        cgroup: peer.cgroup,
        unit: peer.unit,
        generation: 5,
    });
    let cross_uid_server = std::sync::Arc::new(
        molten_fabric_transport::unix_peercred::LocalUnixPeerCredServer::bind(
            sock,
            molten_core::fabric_transport::LocalListenerBindingKind::AfUnixPeerCred,
            other_uid_policy,
        )
        .map_err(|e| format!("bind cross-uid server: {e}"))?,
    );
    let cross_srv = std::sync::Arc::clone(&cross_uid_server);
    let cross_task = tokio::spawn(async move { cross_srv.accept_admitted(&support::VerifiedTestPidfdPort).await });
    let impersonated_hs = molten_transport_fabric::unix_peercred::LocalUnixHandshakeFrame {
        socket_generation: 5,
        capability: molten_core::fabric_transport::LocalPeerCapabilityBinding {
            capability_proof_ref: support::CAP_PROOF.to_owned(),
            holder_uid: peer.uid.wrapping_add(1),
            holder_unit_ref: peer.unit.to_owned(),
            requested_port: String::from("molten.fabric.control.v1"),
        },
    };
    if molten_fabric_transport::unix_peercred::LocalUnixPeerCredClient::connect_and_handshake(sock, &impersonated_hs)
        .await
        .is_ok()
    {
        return Err(String::from("cross-UID client must be denied"));
    }
    let srv_res = cross_task.await.map_err(|e| format!("join cross-uid server: {e}"))?;
    let srv_err = match srv_res {
        Ok(_) => return Err(String::from("server must reject cross-UID peer")),
        Err(err) => err,
    };
    assert_eq!(srv_err.policy_issue(), Some(molten_core::fabric_transport::LocalPeerCredIssue::UidNotAdmitted));
    drop(cross_uid_server);
    std::fs::remove_file(sock).map_err(|e| format!("remove cross-uid socket file: {e}"))?;
    Ok(enforce_policy)
}

async fn verify_cap_and_generation_denials(
    server: &std::sync::Arc<molten_fabric_transport::unix_peercred::LocalUnixPeerCredServer>,
    sock: &std::path::Path,
    uid: u32,
    unit: &str,
) -> Result<(), String> {
    let s1 = std::sync::Arc::clone(server);
    let t1 = tokio::spawn(async move { s1.accept_admitted(&support::VerifiedTestPidfdPort).await });
    let bad_cap_hs = molten_transport_fabric::unix_peercred::LocalUnixHandshakeFrame {
        socket_generation: 5,
        capability: molten_core::fabric_transport::LocalPeerCapabilityBinding {
            capability_proof_ref: String::from("not-a-blake3-proof"),
            holder_uid: uid,
            holder_unit_ref: unit.to_owned(),
            requested_port: String::from("molten.fabric.control.v1"),
        },
    };
    if molten_fabric_transport::unix_peercred::LocalUnixPeerCredClient::connect_and_handshake(sock, &bad_cap_hs)
        .await
        .is_ok()
    {
        return Err(String::from("bad capability client must be denied"));
    }
    let err1 = match t1.await.map_err(|e| format!("join t1: {e}"))? {
        Ok(_) => return Err(String::from("missing cap proof must deny")),
        Err(err) => err,
    };
    assert_eq!(err1.policy_issue(), Some(molten_core::fabric_transport::LocalPeerCredIssue::MissingCapabilityProof));

    let s2 = std::sync::Arc::clone(server);
    let t2 = tokio::spawn(async move { s2.accept_admitted(&support::VerifiedTestPidfdPort).await });
    let stale_hs = molten_transport_fabric::unix_peercred::LocalUnixHandshakeFrame {
        socket_generation: 4,
        capability: molten_core::fabric_transport::LocalPeerCapabilityBinding {
            capability_proof_ref: support::CAP_PROOF.to_owned(),
            holder_uid: uid,
            holder_unit_ref: unit.to_owned(),
            requested_port: String::from("molten.fabric.control.v1"),
        },
    };
    if molten_fabric_transport::unix_peercred::LocalUnixPeerCredClient::connect_and_handshake(sock, &stale_hs)
        .await
        .is_ok()
    {
        return Err(String::from("stale generation client must be denied"));
    }
    let err2 = match t2.await.map_err(|e| format!("join t2: {e}"))? {
        Ok(_) => return Err(String::from("stale generation must deny")),
        Err(err) => err,
    };
    assert_eq!(err2.policy_issue(), Some(molten_core::fabric_transport::LocalPeerCredIssue::StaleSocketGeneration));
    Ok(())
}

async fn verify_pidfd_and_race_denials(
    server: &std::sync::Arc<molten_fabric_transport::unix_peercred::LocalUnixPeerCredServer>,
    sock: &std::path::Path,
    uid: u32,
    unit: &str,
) -> Result<(), String> {
    let valid_hs = molten_transport_fabric::unix_peercred::LocalUnixHandshakeFrame {
        socket_generation: 5,
        capability: molten_core::fabric_transport::LocalPeerCapabilityBinding {
            capability_proof_ref: support::CAP_PROOF.to_owned(),
            holder_uid: uid,
            holder_unit_ref: unit.to_owned(),
            requested_port: String::from("molten.fabric.control.v1"),
        },
    };

    let s3 = std::sync::Arc::clone(server);
    let t3 = tokio::spawn(async move {
        s3.accept_admitted(&molten_node_host::zero_trust::unix_peercred::ProcfsPeerProvenanceInspector)
            .await
    });
    if molten_fabric_transport::unix_peercred::LocalUnixPeerCredClient::connect_and_handshake(sock, &valid_hs)
        .await
        .is_ok()
    {
        return Err(String::from("unverified pidfd client must be denied"));
    }
    let err3 = match t3.await.map_err(|e| format!("join t3: {e}"))? {
        Ok(_) => return Err(String::from("SoPeerCredOnly must deny")),
        Err(err) => err,
    };
    assert_eq!(
        err3.policy_issue(),
        Some(molten_core::fabric_transport::LocalPeerCredIssue::MissingPidfdVerification)
    );

    let s4 = std::sync::Arc::clone(server);
    let t4 = tokio::spawn(async move { s4.accept_admitted(&support::PidRaceDetectingPort).await });
    if molten_fabric_transport::unix_peercred::LocalUnixPeerCredClient::connect_and_handshake(sock, &valid_hs)
        .await
        .is_ok()
    {
        return Err(String::from("PID reuse race client must be denied"));
    }
    let err4 = match t4.await.map_err(|e| format!("join t4: {e}"))? {
        Ok(_) => return Err(String::from("PID race must deny")),
        Err(err) => err,
    };
    assert!(matches!(
        err4,
        molten_fabric_transport::unix_peercred::LocalSocketError::Host(
            molten_node_host::zero_trust::unix_peercred::LocalUnixError::PidReuseRaceDetected { .. }
        )
    ));
    Ok(())
}

// r[verify molten.fabric_transport.local_unix_peercred_transport]
#[tokio::test]
async fn live_af_unix_peercred_planted_negatives_deny_with_exact_typed_errors() {
    let (uid, _gid, cgroup, unit) = support::current_process_peercred_and_provenance().expect("peercred provenance");
    let (dir, sock) = support::unique_socket_path(&std::env::temp_dir(), "negatives").expect("unique socket path");

    let enforce_policy = verify_loopback_and_cross_uid_denials(&sock, ProvenanceSpec {
        uid,
        cgroup: &cgroup,
        unit: &unit,
    })
    .await
    .expect("loopback and cross-uid");
    let server = std::sync::Arc::new(
        molten_fabric_transport::unix_peercred::LocalUnixPeerCredServer::bind(
            &sock,
            molten_core::fabric_transport::LocalListenerBindingKind::AfUnixPeerCred,
            enforce_policy,
        )
        .expect("bind enforce server"),
    );

    verify_cap_and_generation_denials(&server, &sock, uid, &unit).await.expect("cap and generation");
    verify_pidfd_and_race_denials(&server, &sock, uid, &unit).await.expect("pidfd and race");
    std::fs::remove_dir_all(&dir).expect("clean up negatives socket temp dir");
}

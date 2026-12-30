//! Unit tests for `molten.fabric.local-unix-peercred.v1` admission laws.

use alloc::string::ToString;

use super::*;

const CAP_PROOF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";

fn sample_policy(mode: LocalTransportEnforcementMode) -> LocalPeerAdmissionPolicy {
    LocalPeerAdmissionPolicy {
        profile_id: LOCAL_UNIX_PEERCRED_PROFILE.to_string(),
        allowed_uids: alloc::vec![1000],
        allowed_cgroup_prefixes: alloc::vec!["system.slice/aspen-agent.service".to_string()],
        allowed_units: alloc::vec!["aspen-agent.service".to_string()],
        expected_socket_generation: 7,
        requires_pidfd_verification: true,
        enforcement_mode: mode,
    }
}

fn sample_observation() -> LocalPeerCredentialObservation {
    LocalPeerCredentialObservation {
        schema: LOCAL_UNIX_PEERCRED_OBSERVATION_SCHEMA.to_string(),
        uid: 1000,
        gid: 1000,
        pid: 4242,
        cgroup_class_ref: "system.slice/aspen-agent.service".to_string(),
        systemd_unit_ref: "aspen-agent.service".to_string(),
        socket_generation: 7,
        auth_mechanism: LocalPeerAuthMechanism::SoPeerCredAndPidfd,
        is_pidfd_verified: true,
    }
}

fn sample_capability() -> LocalPeerCapabilityBinding {
    LocalPeerCapabilityBinding {
        capability_proof_ref: CAP_PROOF.to_string(),
        holder_uid: 1000,
        holder_unit_ref: "aspen-agent.service".to_string(),
        requested_port: "molten.fabric.control.v1".to_string(),
    }
}

// r[verify molten.fabric_transport.local_unix_peercred_transport]
#[test]
fn local_unix_peercred_admits_matching_provenance_and_capability() {
    let policy = sample_policy(LocalTransportEnforcementMode::Enforce);
    let obs = sample_observation();
    let cap = sample_capability();
    let receipt = admit_local_unix_peer(&policy, &obs, &cap).expect("matching local peer should admit");
    assert_eq!(receipt.profile_id, LOCAL_UNIX_PEERCRED_PROFILE);
    assert_eq!(receipt.verified_uid, 1000);
    assert_eq!(receipt.socket_generation, 7);
    assert!(crate::shared::is_canonical_blake3_ref(&receipt.receipt_ref));
    assert!(
        validate_local_listener_binding(
            LocalListenerBindingKind::AfUnixPeerCred,
            LocalTransportEnforcementMode::Enforce
        )
        .is_ok()
    );
}

// r[verify molten.fabric_transport.local_unix_peercred_transport]
#[test]
fn local_unix_peercred_rejects_loopback_http_cross_uid_raced_pidfd_and_missing_cap() {
    assert_eq!(
        validate_local_listener_binding(
            LocalListenerBindingKind::LoopbackHttpLegacy,
            LocalTransportEnforcementMode::Enforce,
        ),
        Err(LocalPeerCredIssue::LoopbackHttpForbiddenInEnforce)
    );

    let policy = sample_policy(LocalTransportEnforcementMode::Enforce);

    let mut wrong_uid = sample_observation();
    wrong_uid.uid = 2000;
    assert_eq!(
        admit_local_unix_peer(&policy, &wrong_uid, &sample_capability()),
        Err(LocalPeerCredIssue::UidNotAdmitted)
    );

    let mut unverified_pidfd = sample_observation();
    unverified_pidfd.is_pidfd_verified = false;
    assert_eq!(
        admit_local_unix_peer(&policy, &unverified_pidfd, &sample_capability()),
        Err(LocalPeerCredIssue::MissingPidfdVerification)
    );

    let mut missing_cap = sample_capability();
    missing_cap.capability_proof_ref = "not-a-blake3-ref".to_string();
    assert_eq!(
        admit_local_unix_peer(&policy, &sample_observation(), &missing_cap),
        Err(LocalPeerCredIssue::MissingCapabilityProof)
    );

    let mut wrong_holder = sample_capability();
    wrong_holder.holder_unit_ref = "other.service".to_string();
    assert_eq!(
        admit_local_unix_peer(&policy, &sample_observation(), &wrong_holder),
        Err(LocalPeerCredIssue::CapabilityHolderUnitMismatch)
    );

    let mut traversal_cgroup = sample_observation();
    traversal_cgroup.cgroup_class_ref = "system.slice/../user.slice".to_string();
    assert_eq!(
        admit_local_unix_peer(&policy, &traversal_cgroup, &sample_capability()),
        Err(LocalPeerCredIssue::InvalidCgroupClass)
    );
}

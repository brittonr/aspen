//! Zero-Trust `t1` local `AF_UNIX` `SO_PEERCRED`/`SO_PEERPIDFD` authority tests.

use alloc::string::ToString;

use super::*;

struct LocalPeerFixture {
    holder_ref: alloc::string::String,
    policy: LocalPeerAuthorityPolicy,
    obs: molten_core::fabric_transport::local_unix_peercred::LocalPeerCredentialObservation,
    binding: molten_core::fabric_transport::local_unix_peercred::LocalPeerCapabilityBinding,
    proofset: crate::credential::tokens::CapabilityProofset,
    cap_req: crate::credential::tokens::CapabilityRequest,
}

fn sample_local_peer_fixture() -> LocalPeerFixture {
    let holder_ref = b3('a');
    let policy_ref = b3('b');
    let (proofset, cap_req) = sample_capability_pair("fabric-control", &holder_ref, &policy_ref, 100);
    let proofset_ref = molten_preserves_core::build::canonical_hash(
        &crate::credential::tokens::capability_proofset_value(&proofset).expect("encode proofset"),
    );
    let policy = LocalPeerAuthorityPolicy {
        transport_policy: molten_core::fabric_transport::local_unix_peercred::LocalPeerAdmissionPolicy {
            profile_id: molten_core::fabric_transport::local_unix_peercred::LOCAL_UNIX_PEERCRED_PROFILE.to_string(),
            allowed_uids: alloc::vec![1000],
            allowed_cgroup_prefixes: alloc::vec!["system.slice/aspen-agent.service".to_string()],
            allowed_units: alloc::vec!["aspen-agent.service".to_string()],
            expected_socket_generation: 7,
            requires_pidfd_verification: true,
            enforcement_mode:
                molten_core::fabric_transport::local_unix_peercred::LocalTransportEnforcementMode::Enforce,
        },
        holder_bindings: alloc::vec![LocalPeerHolderBinding {
            uid: 1000,
            required_gid: Some(1000),
            systemd_unit_ref: "aspen-agent.service".to_string(),
            holder_ref: holder_ref.clone(),
            allowed_ports: alloc::vec!["molten.fabric.control.v1".to_string()],
        }],
        required_policy_refs: alloc::vec![policy_ref],
    };
    let obs = molten_core::fabric_transport::local_unix_peercred::LocalPeerCredentialObservation {
        schema: molten_core::fabric_transport::local_unix_peercred::LOCAL_UNIX_PEERCRED_OBSERVATION_SCHEMA.to_string(),
        uid: 1000,
        gid: 1000,
        pid: 4242,
        cgroup_class_ref: "system.slice/aspen-agent.service".to_string(),
        systemd_unit_ref: "aspen-agent.service".to_string(),
        socket_generation: 7,
        auth_mechanism: molten_core::fabric_transport::local_unix_peercred::LocalPeerAuthMechanism::SoPeerCredAndPidfd,
        is_pidfd_verified: true,
    };
    let binding = molten_core::fabric_transport::local_unix_peercred::LocalPeerCapabilityBinding {
        capability_proof_ref: proofset_ref,
        holder_uid: 1000,
        holder_unit_ref: "aspen-agent.service".to_string(),
        requested_port: "molten.fabric.control.v1".to_string(),
    };
    LocalPeerFixture {
        holder_ref,
        policy,
        obs,
        binding,
        proofset,
        cap_req,
    }
}

fn assert_local_peer_denials(fixture: LocalPeerFixture) {
    // Negative 2: OS peer credentials alone (no capability proofset) NEVER grant ambient authority.
    assert_eq!(
        admit_local_unix_peer_authority(&fixture.policy, &LocalPeerAuthorityRequest {
            observation: fixture.obs.clone(),
            capability_binding: fixture.binding.clone(),
            proofset: None,
            capability_request: None,
        }),
        Err(LocalPeerAuthorityError::AmbientOsIdentityForbidden)
    );

    // Negative 3: GID mismatch denies fail-closed.
    let mut bad_gid = fixture.obs.clone();
    bad_gid.gid = 2000;
    assert_eq!(
        admit_local_unix_peer_authority(&fixture.policy, &LocalPeerAuthorityRequest {
            observation: bad_gid,
            capability_binding: fixture.binding.clone(),
            proofset: Some(fixture.proofset.clone()),
            capability_request: Some(fixture.cap_req.clone()),
        }),
        Err(LocalPeerAuthorityError::GidNotAdmitted {
            expected: 1000,
            actual: 2000
        })
    );

    // Negative 4: Stale socket generation denies fail-closed.
    let mut stale_gen = fixture.obs.clone();
    stale_gen.socket_generation = 6;
    assert_eq!(
        admit_local_unix_peer_authority(&fixture.policy, &LocalPeerAuthorityRequest {
            observation: stale_gen,
            capability_binding: fixture.binding.clone(),
            proofset: Some(fixture.proofset.clone()),
            capability_request: Some(fixture.cap_req.clone()),
        }),
        Err(LocalPeerAuthorityError::TransportPolicyDenied(
            molten_core::fabric_transport::local_unix_peercred::LocalPeerCredIssue::StaleSocketGeneration
        ))
    );

    // Negative 5: Proofset holder_ref mismatch denies fail-closed.
    let (other_proofset, other_req) = sample_capability_pair("fabric-control", &b3('e'), &b3('b'), 100);
    assert_eq!(
        admit_local_unix_peer_authority(&fixture.policy, &LocalPeerAuthorityRequest {
            observation: fixture.obs,
            capability_binding: fixture.binding,
            proofset: Some(other_proofset),
            capability_request: Some(other_req),
        }),
        Err(LocalPeerAuthorityError::HolderRefMismatch)
    );
}

// r[verify molten.fabric_transport.local_unix_peercred_transport]
#[test]
fn t1_local_unix_peercred_binds_provenance_to_capability_and_forbids_ambient_os_identity() {
    let fixture = sample_local_peer_fixture();

    // Positive: kernel provenance + admitted capability proofset mints witness + receipt.
    let (witness, receipt) = admit_local_unix_peer_authority(&fixture.policy, &LocalPeerAuthorityRequest {
        observation: fixture.obs.clone(),
        capability_binding: fixture.binding.clone(),
        proofset: Some(fixture.proofset.clone()),
        capability_request: Some(fixture.cap_req.clone()),
    })
    .expect("valid local peer authority admits");
    assert_eq!(witness.verified_uid(), 1000);
    assert_eq!(witness.verified_gid(), 1000);
    assert_eq!(witness.socket_generation(), 7);
    assert_eq!(receipt.holder_ref, fixture.holder_ref);

    // Negative 1: Loopback HTTP forbidden in Enforce.
    assert_eq!(
        validate_local_listener_binding_policy(
            molten_core::fabric_transport::local_unix_peercred::LocalListenerBindingKind::LoopbackHttpLegacy,
            molten_core::fabric_transport::local_unix_peercred::LocalTransportEnforcementMode::Enforce
        ),
        Err(LocalPeerAuthorityError::TransportPolicyDenied(
            molten_core::fabric_transport::local_unix_peercred::LocalPeerCredIssue::LoopbackHttpForbiddenInEnforce
        ))
    );

    assert_local_peer_denials(fixture);
}

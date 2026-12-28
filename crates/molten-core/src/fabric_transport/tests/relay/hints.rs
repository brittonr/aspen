//! Unit tests for `SignedAddressHint` positive/negative validation and operation authority.

// r[verify molten.fabric_transport.mesh_relay_and_signed_hints]

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[test]
fn signed_address_hint_accepts_valid_and_denies_scope_epoch_revocation_and_skew() {
    let (registry, context, hint, envelope) = sample_registry_and_context();
    let valid_sig = HintSignatureStatus::Verified {
        signer_endpoint_id: hint.signer_endpoint_id.clone(),
        signed_digest: hint_signing_digest(&hint),
    };
    let submission = SignedHintSubmission {
        hint: &hint,
        signature: &valid_sig,
        envelope: &envelope,
    };
    let admitted = validate_signed_address_hint(&submission, &registry, &context).expect("valid hint");
    assert!(!admitted.authority_claim.is_authority_grant());
    assert_eq!(admitted.locators.len(), 2);

    let mut wrong_reader = context.clone();
    wrong_reader.reader_member_id = MemberId::new("member-outsider").expect("outsider");
    assert_eq!(
        validate_signed_address_hint(&submission, &registry, &wrong_reader),
        Err(MeshRelayIssue::RecipientNotInScope)
    );

    let mut advanced_epoch = context.clone();
    advanced_epoch.current_membership_epoch = MembershipEpoch::new(4).expect("epoch 4");
    assert!(matches!(
        validate_signed_address_hint(&submission, &registry, &advanced_epoch),
        Err(MeshRelayIssue::StaleMembershipEpoch {
            current: 4,
            observed: 3
        })
    ));

    let mut revoked_ctx = context.clone();
    revoked_ctx.revoked_members.insert(hint.member_id.clone());
    assert_eq!(
        validate_signed_address_hint(&submission, &registry, &revoked_ctx),
        Err(MeshRelayIssue::MemberRevoked)
    );

    let mut expired_ctx = context.clone();
    expired_ctx.observed_now_ms = TimestampMs::new(130_000);
    assert_eq!(
        validate_signed_address_hint(&submission, &registry, &expired_ctx),
        Err(MeshRelayIssue::HintExpiredBeyondClockSkew)
    );

    let mut future_ctx = context;
    future_ctx.observed_now_ms = TimestampMs::new(89_000);
    assert_eq!(
        validate_signed_address_hint(&submission, &registry, &future_ctx),
        Err(MeshRelayIssue::IssuedBeyondClockSkew)
    );
}

#[test]
fn signed_address_hint_denies_prohibited_addresses_and_zero_rtt_operations() {
    let (registry, context, hint, envelope) = sample_registry_and_context();
    for bad_addr in [
        HintAddress::DirectSocket(core::net::SocketAddr::new(
            core::net::IpAddr::V4(core::net::Ipv4Addr::LOCALHOST),
            4433,
        )),
        HintAddress::DirectSocket(core::net::SocketAddr::new(
            core::net::IpAddr::V4(core::net::Ipv4Addr::UNSPECIFIED),
            4433,
        )),
        HintAddress::DirectSocket(core::net::SocketAddr::new(
            core::net::IpAddr::V4(core::net::Ipv4Addr::new(224, 0, 0, 1)),
            4433,
        )),
        HintAddress::DirectSocket(core::net::SocketAddr::new(
            core::net::IpAddr::V6(core::net::Ipv6Addr::new(0, 0, 0, 0, 0, 0xffff, 0x7f00, 1)),
            4433,
        )),
        HintAddress::AllowlistedRelay(OperatorRelayUrl::parse("https://rogue-relay.example.net").expect("url")),
    ] {
        let mut bad_hint = hint.clone();
        bad_hint.bounded_addrs = vec![bad_addr];
        let bad_sig = HintSignatureStatus::Verified {
            signer_endpoint_id: bad_hint.signer_endpoint_id.clone(),
            signed_digest: hint_signing_digest(&bad_hint),
        };
        assert!(
            validate_signed_address_hint(
                &SignedHintSubmission {
                    hint: &bad_hint,
                    signature: &bad_sig,
                    envelope: &envelope,
                },
                &registry,
                &context,
            )
            .is_err()
        );
    }

    let op_check = RelayOperationAuthorityCheck {
        connection_remote_id: hint.signer_endpoint_id.clone(),
        expected_member_endpoint: hint.signer_endpoint_id,
        zero_rtt: ZeroRttPolicy::Attempted,
        membership_status: MembershipStatus::Active,
        peer_authority: admitted_peer(),
    };
    assert_eq!(verify_mesh_relay_operation_authority(&op_check), Err(MeshRelayIssue::ZeroRttEarlyDataDenied));
}

#[test]
fn scope_key_rotation_retires_old_keys_and_blocks_outsiders_and_revoked_members() {
    let (reg, _, _, _) = sample_registry_and_context();
    let cluster = ClusterId::new("cluster-prod-1").expect("cluster");
    let scope_a = RecipientScopeId::new("scope-raft-east").expect("scope a");
    let m1 = MemberId::new("member-1").expect("m1");
    let m2 = MemberId::new("member-2").expect("m2");
    let m3 = MemberId::new("member-3").expect("m3");

    let mut rec_b = alloc::collections::BTreeSet::new();
    rec_b.insert(m3.clone());
    let reg = provision_scope_key(&reg, ScopeKeyDescriptor {
        key_id: ScopeKeyId::new(SCOPE_KEY_B1).expect("kb1"),
        cluster_id: cluster.clone(),
        scope_id: RecipientScopeId::new("scope-raft-west").expect("scope b"),
        membership_epoch: MembershipEpoch::new(3).expect("e3"),
        key_generation: ScopeKeyGeneration::new(1).expect("kg1"),
        provisioning_source: KeyProvisioningSource::OutOfBandOperatorBootstrap {
            authority_ref: CA_BOOTSTRAP_REF.to_string(),
        },
        authorized_recipients: rec_b,
    })
    .expect("provision B");

    assert_eq!(
        authorize_scope_decryption(&reg, &ScopeDecryptionCheck {
            reader: &m3,
            cluster_id: &cluster,
            scope_id: &scope_a,
            key_id: &ScopeKeyId::new(SCOPE_KEY_A1).expect("ka1"),
            current_epoch: MembershipEpoch::new(3).expect("e3"),
        }),
        Err(MeshRelayIssue::RecipientNotInScope)
    );

    let mut remaining = alloc::collections::BTreeSet::new();
    remaining.insert(m1.clone());
    let mut revoked = alloc::collections::BTreeSet::new();
    revoked.insert(m2.clone());
    let rotated = rotate_scope_key(&reg, ScopeKeyRotationRequest {
        scope_id: scope_a.clone(),
        next_key_id: ScopeKeyId::new(SCOPE_KEY_A2).expect("ka2"),
        next_membership_epoch: MembershipEpoch::new(4).expect("e4"),
        next_key_generation: ScopeKeyGeneration::new(2).expect("kg2"),
        provisioning_source: KeyProvisioningSource::ClusterCaBootstrap {
            authority_ref: CA_BOOTSTRAP_REF.to_string(),
        },
        next_authorized_recipients: remaining,
        newly_revoked_members: revoked,
    })
    .expect("rotate A");

    assert_eq!(
        authorize_scope_decryption(&rotated, &ScopeDecryptionCheck {
            reader: &m1,
            cluster_id: &cluster,
            scope_id: &scope_a,
            key_id: &ScopeKeyId::new(SCOPE_KEY_A1).expect("old"),
            current_epoch: MembershipEpoch::new(4).expect("e4"),
        }),
        Err(MeshRelayIssue::RetiredScopeKey)
    );
    assert_eq!(
        authorize_scope_decryption(&rotated, &ScopeDecryptionCheck {
            reader: &m2,
            cluster_id: &cluster,
            scope_id: &scope_a,
            key_id: &ScopeKeyId::new(SCOPE_KEY_A2).expect("new"),
            current_epoch: MembershipEpoch::new(4).expect("e4"),
        }),
        Err(MeshRelayIssue::MemberRevoked)
    );
}

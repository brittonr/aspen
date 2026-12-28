//! Bounded Hegel properties for `molten-iroh-mesh-relay-v1` and `SignedAddressHint` laws.

// r[verify molten.fabric_transport.mesh_relay_and_signed_hints]

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const KEY_HEX_PREFIXES: [&str; 6] = [
    "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
    "blake3:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
    "blake3:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd",
    "blake3:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee",
    "blake3:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
];

fn prohibited_address(choice: u8) -> HintAddress {
    match choice % 5 {
        0 => HintAddress::DirectSocket(core::net::SocketAddr::new(
            core::net::IpAddr::V4(core::net::Ipv4Addr::LOCALHOST),
            4433,
        )),
        1 => HintAddress::DirectSocket(core::net::SocketAddr::new(
            core::net::IpAddr::V4(core::net::Ipv4Addr::UNSPECIFIED),
            4433,
        )),
        2 => HintAddress::DirectSocket(core::net::SocketAddr::new(
            core::net::IpAddr::V4(core::net::Ipv4Addr::new(239, 1, 2, 3)),
            4433,
        )),
        3 => HintAddress::DirectSocket(core::net::SocketAddr::new(
            core::net::IpAddr::V6(core::net::Ipv6Addr::LOCALHOST),
            4433,
        )),
        _ => HintAddress::DirectSocket(core::net::SocketAddr::new(
            core::net::IpAddr::V4(core::net::Ipv4Addr::new(10, 0, 0, 5)),
            0,
        )),
    }
}

#[hegel::test(test_cases = 120, derandomize = true, database = None)]
fn hegel_mesh_relay_signed_hint_denies_all_planted_violations(tc: hegel::TestCase) {
    let (registry, mut context, mut hint, mut envelope) = sample_registry_and_context();

    let is_wrong_recipient = tc.draw(hegel::generators::booleans());
    let is_stale_epoch = tc.draw(hegel::generators::booleans());
    let is_revoked_member = tc.draw(hegel::generators::booleans());
    let has_prohibited_addr = tc.draw(hegel::generators::booleans());
    let is_expired_skew = tc.draw(hegel::generators::booleans());
    let has_bad_signature = tc.draw(hegel::generators::booleans());
    let is_direct_lan_profile = tc.draw(hegel::generators::booleans());

    if is_wrong_recipient {
        context.reader_member_id = MemberId::new("member-out-of-scope").expect("outsider");
    }
    if is_stale_epoch {
        context.current_membership_epoch = MembershipEpoch::new(4).expect("epoch 4");
    }
    if is_revoked_member {
        context.revoked_members.insert(hint.member_id.clone());
    }
    if has_prohibited_addr {
        let choice = tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(4));
        hint.bounded_addrs = vec![prohibited_address(choice)];
    }
    if is_expired_skew {
        let extra = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(10_000));
        context.observed_now_ms =
            TimestampMs::new(hint.expires_at_ms.get() + context.profile.max_clock_skew_ms.get() + extra);
    }
    if is_direct_lan_profile {
        envelope.profile_id = DIRECT_LAN_STREAM_PROFILE.to_string();
        envelope.aad_digest = envelope_aad_digest(&envelope);
    }

    let signature = if has_bad_signature {
        HintSignatureStatus::MissingOrInvalid
    } else {
        HintSignatureStatus::Verified {
            signer_endpoint_id: hint.signer_endpoint_id.clone(),
            signed_digest: hint_signing_digest(&hint),
        }
    };

    let has_violation = is_wrong_recipient
        || is_stale_epoch
        || is_revoked_member
        || has_prohibited_addr
        || is_expired_skew
        || has_bad_signature
        || is_direct_lan_profile;

    let result = validate_signed_address_hint(
        &SignedHintSubmission {
            hint: &hint,
            signature: &signature,
            envelope: &envelope,
        },
        &registry,
        &context,
    );
    if has_violation {
        assert!(result.is_err(), "planted violation must fail closed");
    } else {
        let admitted = result.expect("clean hint must validate");
        assert!(!admitted.authority_claim.is_authority_grant());
    }
}

struct RotationFenceExpectation<'a> {
    cluster: &'a ClusterId,
    scope: &'a RecipientScopeId,
    step: usize,
    next_key_id: &'a ScopeKeyId,
    current_epoch: MembershipEpoch,
    is_peer_revoked: bool,
}

fn assert_rotation_fences(registry: &ScopeKeyRegistry, expected: &RotationFenceExpectation<'_>) {
    let keeper = MemberId::new("member-keeper").expect("keeper");
    let peer = MemberId::new("member-peer").expect("peer");
    let outsider = MemberId::new("member-outsider").expect("outsider");

    assert_eq!(
        authorize_scope_decryption(registry, &ScopeDecryptionCheck {
            reader: &keeper,
            cluster_id: expected.cluster,
            scope_id: expected.scope,
            key_id: expected.next_key_id,
            current_epoch: expected.current_epoch,
        }),
        Ok(())
    );
    for old_hex in KEY_HEX_PREFIXES.iter().take(expected.step) {
        let old_key = ScopeKeyId::new(old_hex).expect("old key");
        assert_eq!(
            authorize_scope_decryption(registry, &ScopeDecryptionCheck {
                reader: &keeper,
                cluster_id: expected.cluster,
                scope_id: expected.scope,
                key_id: &old_key,
                current_epoch: expected.current_epoch,
            }),
            Err(MeshRelayIssue::RetiredScopeKey)
        );
    }
    assert_eq!(
        authorize_scope_decryption(registry, &ScopeDecryptionCheck {
            reader: &outsider,
            cluster_id: expected.cluster,
            scope_id: expected.scope,
            key_id: expected.next_key_id,
            current_epoch: expected.current_epoch,
        }),
        Err(MeshRelayIssue::RecipientNotInScope)
    );
    if expected.is_peer_revoked {
        assert_eq!(
            authorize_scope_decryption(registry, &ScopeDecryptionCheck {
                reader: &peer,
                cluster_id: expected.cluster,
                scope_id: expected.scope,
                key_id: expected.next_key_id,
                current_epoch: expected.current_epoch,
            }),
            Err(MeshRelayIssue::MemberRevoked)
        );
    }
}

#[hegel::test(test_cases = 100, derandomize = true, database = None)]
fn hegel_mesh_relay_scope_key_rotation_fences_old_keys_and_revoked_members(tc: hegel::TestCase) {
    let cluster = ClusterId::new("cluster-hegel").expect("cluster");
    let scope = RecipientScopeId::new("scope-alpha").expect("scope");
    let keeper = MemberId::new("member-keeper").expect("keeper");
    let peer = MemberId::new("member-peer").expect("peer");
    let authority = KEY_HEX_PREFIXES[5];

    let mut initial_recipients = alloc::collections::BTreeSet::new();
    initial_recipients.insert(keeper.clone());
    initial_recipients.insert(peer.clone());

    let mut registry = provision_scope_key(&ScopeKeyRegistry::new(cluster.clone()), ScopeKeyDescriptor {
        key_id: ScopeKeyId::new(KEY_HEX_PREFIXES[0]).expect("k0"),
        cluster_id: cluster.clone(),
        scope_id: scope.clone(),
        membership_epoch: MembershipEpoch::new(1).expect("e1"),
        key_generation: ScopeKeyGeneration::new(1).expect("kg1"),
        provisioning_source: KeyProvisioningSource::OutOfBandOperatorBootstrap {
            authority_ref: authority.to_string(),
        },
        authorized_recipients: initial_recipients,
    })
    .expect("provision initial");

    let rotations = tc.draw(hegel::generators::integers::<usize>().min_value(1).max_value(4));
    let mut epoch = 1_u64;
    let mut key_gen = 1_u64;
    let mut is_peer_revoked = false;

    for (step, next_key_hex) in KEY_HEX_PREFIXES.iter().enumerate().take(rotations + 1).skip(1) {
        let should_revoke_peer = !is_peer_revoked && tc.draw(hegel::generators::booleans());
        epoch += 1;
        key_gen += 1;

        let mut next_recipients = alloc::collections::BTreeSet::new();
        next_recipients.insert(keeper.clone());
        let mut newly_revoked = alloc::collections::BTreeSet::new();
        if should_revoke_peer {
            newly_revoked.insert(peer.clone());
            is_peer_revoked = true;
        } else if !is_peer_revoked {
            next_recipients.insert(peer.clone());
        }

        let next_key_id = ScopeKeyId::new(next_key_hex).expect("next key");
        let current_epoch = MembershipEpoch::new(epoch).expect("epoch");
        registry = rotate_scope_key(&registry, ScopeKeyRotationRequest {
            scope_id: scope.clone(),
            next_key_id: next_key_id.clone(),
            next_membership_epoch: current_epoch,
            next_key_generation: ScopeKeyGeneration::new(key_gen).expect("kgen"),
            provisioning_source: KeyProvisioningSource::ClusterCaBootstrap {
                authority_ref: authority.to_string(),
            },
            next_authorized_recipients: next_recipients,
            newly_revoked_members: newly_revoked,
        })
        .expect("rotate");

        assert_rotation_fences(&registry, &RotationFenceExpectation {
            cluster: &cluster,
            scope: &scope,
            step,
            next_key_id: &next_key_id,
            current_epoch,
            is_peer_revoked,
        });
    }
}

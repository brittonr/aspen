//! Tests for asymmetric partition convergence via range bisection + Ed25519 signed digest
//! anti-entropy, revocation-during-catch-up, and out-of-scope admitted-member confidentiality
//! during an IP rebind while live `/iroh-gossip/1` is active.
// r[verify molten.remote_dataspace.live_federated_mesh_sync]

use std::collections::BTreeSet;
use std::collections::VecDeque;
use std::net::SocketAddr;

use molten_core::fabric_transport::mesh_relay::HINT_NONCE_BYTES;
use molten_core::fabric_transport::mesh_relay::KeyProvisioningSource;
use molten_core::fabric_transport::mesh_relay::MemberId;
use molten_core::fabric_transport::mesh_relay::MembershipEpoch;
use molten_core::fabric_transport::mesh_relay::RecipientScopeId;
use molten_core::fabric_transport::mesh_relay::ScopeKeyDescriptor;
use molten_core::fabric_transport::mesh_relay::ScopeKeyGeneration;
use molten_core::fabric_transport::mesh_relay::ScopeKeyId;
use molten_core::fabric_transport::mesh_relay::ScopeKeyRegistry;
use molten_core::fabric_transport::mesh_relay::provision_scope_key;
use molten_dataspace_core::federated::FacetCleanupInput;
use molten_dataspace_core::federated::FederatedInterestPolicy;
use molten_dataspace_core::journal::causality::RuntimeTurnCause;

use super::super::*;
use super::harness::*;

fn setup_c1_hint_vault(authorized_members: &[&str]) -> (ScopedHintVault, ScopeKeyId) {
    let cid = cluster_id("aspen-c3-mesh").expect("cluster id");
    let scope = RecipientScopeId::new("scope-db-readers").expect("scope id");
    let key_ref = format!("blake3:{}", blake3::hash(b"scope-db-readers-key-v1").to_hex());
    let key_id = ScopeKeyId::new(&key_ref).expect("key id");
    let auth_ref = format!("blake3:{}", blake3::hash(b"operator-bootstrap-v1").to_hex());
    let recipients: BTreeSet<MemberId> =
        authorized_members.iter().map(|m| MemberId::new(m).expect("member id")).collect();
    let registry = provision_scope_key(&ScopeKeyRegistry::new(cid.clone()), ScopeKeyDescriptor {
        key_id: key_id.clone(),
        cluster_id: cid,
        scope_id: scope,
        membership_epoch: MembershipEpoch::new(1).expect("epoch 1"),
        key_generation: ScopeKeyGeneration::new(1).expect("gen 1"),
        provisioning_source: KeyProvisioningSource::OutOfBandOperatorBootstrap {
            authority_ref: auth_ref,
        },
        authorized_recipients: recipients,
    })
    .expect("provision scope key");
    let mut vault = ScopedHintVault::new(registry);
    vault.install_scope_secret(key_id.clone(), [0x5A; 32]);
    (vault, key_id)
}

#[test]
fn asymmetric_partition_rebind_confidentiality_and_revocation_during_catch_up() {
    // Nodes A, B, C are in-scope; admitted peer D is outside node B's `allowed_recipient_scope`
    // while participating in live `/iroh-gossip/1`.
    let mut mesh = FederatedMeshHarness::new(
        &[("node-a", 61), ("node-b", 62), ("node-c", 63), ("node-d", 64)],
        FederatedInterestPolicy::default(),
    );
    let (vault, _key_id) = setup_c1_hint_vault(&["node-a", "node-b", "node-c"]);
    mesh.nodes.get_mut("node-b").expect("node-b").attach_hint_vault(vault);
    mesh.connect_all();

    let now = mesh.now;
    // Seed 12 shared service assertions so range reconciliation exercises bisection (> 8 items).
    let mut seed_q = VecDeque::new();
    for idx in 0..12u32 {
        let (_, actions) = mesh
            .nodes
            .get_mut("node-c")
            .expect("node-c")
            .assert_and_broadcast(
                make_assertion("node-c", "catalog", 1, 500, service_value(&format!("svc-{idx:02}"), "ready")),
                now,
            )
            .expect("seed assertion");
        for act in actions {
            seed_q.push_back(("node-c".to_owned(), act));
        }
    }
    mesh.pump_gossip(seed_q);

    // Node B rebinds to a fresh IP address and operator relay URL while live gossip is running.
    let fresh_ip_str = "203.0.113.42";
    let fresh_addr: SocketAddr = "203.0.113.42:4433".parse().expect("socket addr");
    let fresh_relay = "https://relay-eu.aspen.internal/v1";
    let sealed_hint = mesh
        .nodes
        .get_mut("node-b")
        .expect("node-b")
        .rebind_local_address(RebindHintRequest {
            member_id: "node-b",
            allowed_scope: "scope-db-readers",
            new_addr: fresh_addr,
            relay_url: Some(fresh_relay),
            generation: 2,
            issued_at_ms: 10_000,
            expires_at_ms: 60_000,
            nonce: [0x24; HINT_NONCE_BYTES],
        })
        .expect("seal scoped rebind hint");

    // In-scope peer A decrypts the fresh C1 hint; out-of-scope admitted peer D is denied fail-closed.
    let vault_ref = mesh.nodes["node-b"].hint_vault().expect("vault attached");
    let opened = vault_ref.open_rebind_hint("node-a", 1, &sealed_hint).expect("in-scope peer A decrypts C1 hint");
    assert!(opened.contains(fresh_ip_str));
    assert!(opened.contains(fresh_relay));
    let denied_d = vault_ref
        .open_rebind_hint("node-d", 1, &sealed_hint)
        .expect_err("out-of-scope admitted peer D must be denied hint decryption");
    assert!(matches!(denied_d, FederatedShellError::HintScopeDenied(_)));

    // Asymmetric partition: isolate B from A while B stays connected to C and D.
    mesh.partition_pair("node-a", "node-b");
    let (_, b_actions) = mesh
        .nodes
        .get_mut("node-b")
        .expect("node-b")
        .assert_and_broadcast(make_assertion("node-b", "db-live", 1, 500, service_value("db", "ready")), now)
        .expect("b asserts db");
    let (_, temp_actions) = mesh
        .nodes
        .get_mut("node-b")
        .expect("node-b")
        .assert_and_broadcast(make_assertion("node-b", "ephemeral", 1, 500, service_value("temp-job", "running")), now)
        .expect("b asserts temp-job");
    let mut q = VecDeque::new();
    for act in b_actions.into_iter().chain(temp_actions) {
        q.push_back(("node-b".to_owned(), act));
    }
    mesh.pump_gossip(q);

    // Node A observes lease expiry on `db-live` (or stays behind during partition) while B is
    // still live on C; meanwhile C revokes `ephemeral` on B during catch-up!
    let (revoke_report, revoke_actions) = mesh
        .nodes
        .get_mut("node-c")
        .expect("node-c")
        .revoke_peer_facet_and_broadcast(
            super::super::PeerFacetRevocation {
                origin_node: "node-b",
                facet_id: "ephemeral",
                revocation_epoch: 1,
                capability_id: None,
                reason: "revoked during catch-up",
            },
            now,
        )
        .expect("revoke ephemeral facet");
    assert_eq!(revoke_report.turn_cause, RuntimeTurnCause::Cleanup);
    let mut rq = VecDeque::new();
    for act in revoke_actions {
        rq.push_back(("node-c".to_owned(), act));
    }
    mesh.pump_gossip(rq);

    // Planted negative: tampered Ed25519 signed digest from B is rejected by A.
    let FederatedGossipFrame::Digest(mut tampered_digest) = mesh.nodes["node-b"].signed_digest_frame() else {
        panic!("expected digest frame");
    };
    tampered_digest.assertion_count = tampered_digest.assertion_count.saturating_add(99);
    let sig_err = mesh
        .nodes
        .get_mut("node-a")
        .expect("node-a")
        .handle_frame(FederatedGossipFrame::Digest(tampered_digest))
        .expect_err("tampered signed digest must be rejected");
    assert!(matches!(sig_err, FederatedShellError::InvalidSignature { .. }));

    // Heal partition and run signed-digest + range-bisection anti-entropy between A, B, and C.
    mesh.heal_pair("node-a", "node-b");
    mesh.run_anti_entropy_pair("node-a", "node-b");
    mesh.run_anti_entropy_pair("node-a", "node-c");
    mesh.run_anti_entropy_pair("node-b", "node-c");

    // All reachable replicas converge on the exact authorized live state: `db` is present, and
    // `temp-job` (revoked during catch-up) is absent on all replicas.
    for node_id in ["node-a", "node-b", "node-c"] {
        let state = mesh.nodes[node_id].state();
        assert!(
            state.assertions().values().any(|a| a.value == service_value("db", "ready")),
            "{node_id} must converge on live <service \"db\" \"ready\">"
        );
        assert!(
            !state.assertions().values().any(|a| a.value == service_value("temp-job", "running")),
            "{node_id} must NOT resurrect revoked <service \"temp-job\" \"running\">"
        );
    }

    // Confidentiality assertion: inspect EVERY serialized `/iroh-gossip/1` wire packet delivered to
    // out-of-scope admitted peer D — ZERO bytes of node B's rebound IP, port, or relay URL leaked!
    let peer_d_packets = mesh.observed_wire_packets_for_peer.get("node-d").cloned().unwrap_or_default();
    assert!(!peer_d_packets.is_empty(), "peer D must have participated in live gossip traffic");
    let leak_audit = audit_wire_bytes_for_plaintext_leak(&peer_d_packets, &[
        fresh_ip_str,
        "203.0.113.42:4433",
        fresh_relay,
        "relay-eu.aspen.internal",
    ]);
    assert!(
        leak_audit.is_clean(),
        "out-of-scope admitted peer D leaked plaintext address/relay markers: {:?}",
        leak_audit.leaked_markers
    );
    assert_eq!(
        mesh.nodes["node-b"].gossip().suppression_stats().local_peer_data_bytes_configured,
        0,
        "Aspen gossip driver must never configure local PeerData"
    );

    // Verify per-facet lease expiry cleanup on node A leaves sibling facets intact.
    let expire_report = mesh
        .nodes
        .get_mut("node-a")
        .expect("node-a")
        .cleanup_facet(FacetCleanupInput::LeaseExpired {
            origin_node: "node-b".into(),
            facet_id: "db-live".into(),
            now_tick: 500,
        })
        .expect("lease expired cleanup");
    assert_eq!(expire_report.turn_cause, RuntimeTurnCause::Cleanup);
    assert_eq!(expire_report.retracted_keys.len(), 1);
}

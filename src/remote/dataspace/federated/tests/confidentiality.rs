//! Tests for asymmetric partition convergence via range bisection + Ed25519 signed digest
//! anti-entropy, revocation-during-catch-up, and out-of-scope admitted-member confidentiality
//! during an IP rebind while live `/iroh-gossip/1` is active.
// r[verify molten.remote_dataspace.live_federated_mesh_sync]

use super::super::*;
use super::rig::*;

const FRESH_IP: &str = "203.0.113.42";
const FRESH_ADDR: &str = "203.0.113.42:4433";
const FRESH_RELAY: &str = "https://relay-eu.aspen.internal/v1";

fn setup_c1_hint_vault(
    authorized_members: &[&str],
) -> (ScopedHintVault, molten_core::fabric_transport::mesh_relay::ScopeKeyId) {
    let cid = cluster_id("aspen-c3-mesh").expect("cluster id");
    let scope = molten_core::fabric_transport::mesh_relay::RecipientScopeId::new("scope-db-readers").expect("scope id");
    let key_ref = format!("blake3:{}", blake3::hash(b"scope-db-readers-key-v1").to_hex());
    let key_id = molten_core::fabric_transport::mesh_relay::ScopeKeyId::new(&key_ref).expect("key id");
    let auth_ref = format!("blake3:{}", blake3::hash(b"operator-bootstrap-v1").to_hex());
    let recipients: std::collections::BTreeSet<molten_core::fabric_transport::mesh_relay::MemberId> =
        authorized_members
            .iter()
            .map(|m| molten_core::fabric_transport::mesh_relay::MemberId::new(m).expect("member id"))
            .collect();
    let registry = molten_core::fabric_transport::mesh_relay::provision_scope_key(
        &molten_core::fabric_transport::mesh_relay::ScopeKeyRegistry::new(cid.clone()),
        molten_core::fabric_transport::mesh_relay::ScopeKeyDescriptor {
            key_id: key_id.clone(),
            cluster_id: cid,
            scope_id: scope,
            membership_epoch: molten_core::fabric_transport::mesh_relay::MembershipEpoch::new(1).expect("epoch 1"),
            key_generation: molten_core::fabric_transport::mesh_relay::ScopeKeyGeneration::new(1).expect("gen 1"),
            provisioning_source:
                molten_core::fabric_transport::mesh_relay::KeyProvisioningSource::OutOfBandOperatorBootstrap {
                    authority_ref: auth_ref,
                },
            authorized_recipients: recipients,
        },
    )
    .expect("provision scope key");
    let mut vault = ScopedHintVault::new(registry);
    vault.install_scope_secret(key_id.clone(), [0x5A; 32]);
    debug_assert!(!authorized_members.is_empty());
    debug_assert!(!vault.registry().active_keys.is_empty());
    (vault, key_id)
}

#[test]
fn asymmetric_partition_rebind_confidentiality_and_revocation_during_catch_up() {
    let mut mesh = FederatedMeshHarness::new(
        &[("node-a", 61), ("node-b", 62), ("node-c", 63), ("node-d", 64)],
        molten_dataspace_core::federated::FederatedInterestPolicy::default(),
    );
    let (vault, _key_id) = setup_c1_hint_vault(&["node-a", "node-b", "node-c"]);
    mesh.nodes.get_mut("node-b").expect("node-b").attach_hint_vault(vault);
    mesh.connect_all();

    let now = mesh.now;
    seed_shared_catalog(&mut mesh, now);
    assert_rebind_hint_scoping(&mut mesh);
    run_partition_and_revocation(&mut mesh, now);
    assert_tampered_digest_rejected(&mut mesh);
    assert_converged_and_zero_leak(&mut mesh);
}

fn seed_shared_catalog(mesh: &mut FederatedMeshHarness, now: std::time::Instant) {
    let mut seed_q = std::collections::VecDeque::new();
    for idx in 0..12u32 {
        let (_, actions) = mesh
            .nodes
            .get_mut("node-c")
            .expect("node-c")
            .assert_and_broadcast(
                make_assertion(AssertionSpec {
                    node: "node-c",
                    facet: "catalog",
                    generation: 1,
                    expires_tick: 500,
                    value: service_value(&format!("svc-{idx:02}"), ServiceState("ready")),
                }),
                now,
            )
            .expect("seed assertion");
        for act in actions {
            seed_q.push_back(("node-c".to_owned(), act));
        }
    }
    debug_assert!(!seed_q.is_empty());
    mesh.pump_gossip(seed_q);
    debug_assert!(!mesh.nodes["node-c"].state().assertions().is_empty());
}

fn assert_rebind_hint_scoping(mesh: &mut FederatedMeshHarness) {
    let fresh_addr: std::net::SocketAddr = FRESH_ADDR.parse().expect("socket addr");
    let sealed_hint = mesh
        .nodes
        .get_mut("node-b")
        .expect("node-b")
        .rebind_local_address(RebindHintRequest {
            member_id: "node-b",
            allowed_scope: "scope-db-readers",
            new_addr: fresh_addr,
            relay_url: Some(FRESH_RELAY),
            generation: 2,
            issued_at_ms: 10_000,
            expires_at_ms: 60_000,
            nonce: [0x24; molten_core::fabric_transport::mesh_relay::HINT_NONCE_BYTES],
        })
        .expect("seal scoped rebind hint");

    let vault_ref = mesh.nodes["node-b"].hint_vault().expect("vault attached");
    let opened = vault_ref.open_rebind_hint("node-a", 1, &sealed_hint).expect("in-scope peer A decrypts C1 hint");
    assert!(opened.contains(FRESH_IP));
    assert!(opened.contains(FRESH_RELAY));
    let denied_d = vault_ref
        .open_rebind_hint("node-d", 1, &sealed_hint)
        .expect_err("out-of-scope admitted peer D must be denied hint decryption");
    assert!(matches!(denied_d, FederatedShellError::HintScopeDenied(_)));
}

fn run_partition_and_revocation(mesh: &mut FederatedMeshHarness, now: std::time::Instant) {
    mesh.partition_pair(PeerPair {
        a: "node-a",
        b: "node-b",
    });
    let (_, b_actions) = mesh
        .nodes
        .get_mut("node-b")
        .expect("node-b")
        .assert_and_broadcast(
            make_assertion(AssertionSpec {
                node: "node-b",
                facet: "db-live",
                generation: 1,
                expires_tick: 500,
                value: service_value("db", ServiceState("ready")),
            }),
            now,
        )
        .expect("b asserts db");
    let (_, temp_actions) = mesh
        .nodes
        .get_mut("node-b")
        .expect("node-b")
        .assert_and_broadcast(
            make_assertion(AssertionSpec {
                node: "node-b",
                facet: "ephemeral",
                generation: 1,
                expires_tick: 500,
                value: service_value("temp-job", ServiceState("running")),
            }),
            now,
        )
        .expect("b asserts temp-job");
    let mut q = std::collections::VecDeque::new();
    for act in b_actions.into_iter().chain(temp_actions) {
        q.push_back(("node-b".to_owned(), act));
    }
    mesh.pump_gossip(q);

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
    assert_eq!(revoke_report.turn_cause, molten_dataspace_core::journal::causality::RuntimeTurnCause::Cleanup);
    assert!(!mesh.nodes["node-c"].state().tombstones().is_empty());
    let mut rq = std::collections::VecDeque::new();
    for act in revoke_actions {
        rq.push_back(("node-c".to_owned(), act));
    }
    mesh.pump_gossip(rq);
}

fn assert_tampered_digest_rejected(mesh: &mut FederatedMeshHarness) {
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
}

fn assert_converged_and_zero_leak(mesh: &mut FederatedMeshHarness) {
    mesh.heal_pair(PeerPair {
        a: "node-a",
        b: "node-b",
    });
    mesh.run_anti_entropy_pair(PeerPair {
        a: "node-a",
        b: "node-b",
    });
    mesh.run_anti_entropy_pair(PeerPair {
        a: "node-a",
        b: "node-c",
    });
    mesh.run_anti_entropy_pair(PeerPair {
        a: "node-b",
        b: "node-c",
    });

    for node_id in ["node-a", "node-b", "node-c"] {
        let state = mesh.nodes[node_id].state();
        assert!(
            state.assertions().values().any(|a| a.value == service_value("db", ServiceState("ready"))),
            "{node_id} must converge on live <service \"db\" \"ready\">"
        );
        assert!(
            !state.assertions().values().any(|a| a.value == service_value("temp-job", ServiceState("running"))),
            "{node_id} must NOT resurrect revoked <service \"temp-job\" \"running\">"
        );
    }

    let peer_d_packets = mesh.observed_wire_packets_for_peer.get("node-d").cloned().unwrap_or_default();
    assert!(!peer_d_packets.is_empty(), "peer D must have participated in live gossip traffic");
    let leak_audit = audit_wire_bytes_for_plaintext_leak(&peer_d_packets, &[
        FRESH_IP,
        FRESH_ADDR,
        FRESH_RELAY,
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

    let expire_report = mesh
        .nodes
        .get_mut("node-a")
        .expect("node-a")
        .cleanup_facet(molten_dataspace_core::federated::FacetCleanupInput::LeaseExpired {
            origin_node: "node-b".into(),
            facet_id: "db-live".into(),
            now_tick: 500,
        })
        .expect("lease expired cleanup");
    assert_eq!(expire_report.turn_cause, molten_dataspace_core::journal::causality::RuntimeTurnCause::Cleanup);
    assert_eq!(expire_report.retracted_keys.len(), 1);
}

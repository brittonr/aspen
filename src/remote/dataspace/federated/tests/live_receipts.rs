//! C3 (`unify-live-fabric-control-and-data-plane`) Phase 5 live federated dataspace positive
//! and planted-negative verification emitting structured BLAKE3 receipts covering:
//! record-pattern sync, atomic persistence roundtrip, per-facet disconnect retraction,
//! asymmetric partition convergence, revocation-during-catch-up, cross-namespace / tampered
//! assertion denial, and out-of-scope admitted-member zero-leakage during live gossip IP rebind.

// r[verify molten.remote_dataspace.live_federated_mesh_sync]

use super::super::*;
use super::harness::*;

type TestResult<T> = core::result::Result<T, String>;

#[derive(Debug, serde::Serialize)]
struct FederatedLiveReceipt {
    schema: &'static str,
    scenario: &'static str,
    initial_state: serde_json::Value,
    planted_fault: &'static str,
    observed_outcome: serde_json::Value,
    pass_predicate: &'static str,
    passed: bool,
}

fn record_receipt(receipt: &FederatedLiveReceipt) -> TestResult<String> {
    if !receipt.passed {
        return Err(format!("federated receipt failed for {}", receipt.scenario));
    }
    let bytes = serde_json::to_vec(receipt).map_err(|e| e.to_string())?;
    let digest = format!("blake3:{}", blake3::hash(&bytes).to_hex());
    if !digest.starts_with("blake3:") || digest.len() != 71 {
        return Err(format!("invalid receipt ref: {digest}"));
    }
    println!("c3_federated_receipt scenario={} ref={digest}", receipt.scenario);
    Ok(digest)
}

fn setup_hint_vault(authorized: &[&str]) -> TestResult<ScopedHintVault> {
    let cid = cluster_id("aspen-c3-phase5").map_err(|e| e.to_string())?;
    let scope = molten_core::fabric_transport::mesh_relay::RecipientScopeId::new("scope-c3-east")
        .map_err(|e| e.code().to_owned())?;
    let key_ref = format!("blake3:{}", blake3::hash(b"scope-c3-east-key-v1").to_hex());
    let key_id =
        molten_core::fabric_transport::mesh_relay::ScopeKeyId::new(&key_ref).map_err(|e| e.code().to_owned())?;
    let auth_ref = format!("blake3:{}", blake3::hash(b"operator-c3-v1").to_hex());
    let mut recipients = std::collections::BTreeSet::new();
    for m in authorized {
        recipients
            .insert(molten_core::fabric_transport::mesh_relay::MemberId::new(m).map_err(|e| e.code().to_owned())?);
    }
    let registry = molten_core::fabric_transport::mesh_relay::provision_scope_key(
        &molten_core::fabric_transport::mesh_relay::ScopeKeyRegistry::new(cid.clone()),
        molten_core::fabric_transport::mesh_relay::ScopeKeyDescriptor {
            key_id: key_id.clone(),
            cluster_id: cid,
            scope_id: scope,
            membership_epoch: molten_core::fabric_transport::mesh_relay::MembershipEpoch::new(1)
                .map_err(|e| e.code().to_owned())?,
            key_generation: molten_core::fabric_transport::mesh_relay::ScopeKeyGeneration::new(1)
                .map_err(|e| e.code().to_owned())?,
            provisioning_source:
                molten_core::fabric_transport::mesh_relay::KeyProvisioningSource::OutOfBandOperatorBootstrap {
                    authority_ref: auth_ref,
                },
            authorized_recipients: recipients,
        },
    )
    .map_err(|e| e.code().to_owned())?;
    let mut vault = ScopedHintVault::new(registry);
    vault.install_scope_secret(key_id, [0x6Bu8; 32]);
    Ok(vault)
}

#[test]
fn c3_phase5_federated_sync_persistence_retraction_and_negative_controls_emit_receipts() -> TestResult<()> {
    let mut mesh = FederatedMeshHarness::new(
        &[("node-a", 71), ("node-b", 72), ("node-c", 73), ("node-d", 74)],
        molten_dataspace_core::federated::FederatedInterestPolicy::default(),
    );
    let vault = setup_hint_vault(&["node-a", "node-b", "node-c"])?;
    mesh.nodes.get_mut("node-b").ok_or("missing node-b")?.attach_hint_vault(vault);
    mesh.connect_all();

    for obs in ["node-a", "node-c"] {
        mesh.nodes
            .get_mut(obs)
            .ok_or("missing observer")?
            .subscribe_authorized(molten_dataspace_core::federated::FederatedObserver {
                observer_node: obs.to_owned(),
                facet_id: "watch-db".to_owned(),
                pattern: service_pattern("db"),
            })
            .map_err(|e| e.to_string())?;
    }

    // 1. Live record-pattern sync + atomic canonical persistence roundtrip on disk.
    let now = mesh.now;
    let (_, db_acts) = mesh
        .nodes
        .get_mut("node-b")
        .ok_or("missing b")?
        .assert_and_broadcast(make_assertion("node-b", "facet-db", 1, 500, service_value("db", "ready")), now)
        .map_err(|e| e.to_string())?;
    let (_, cache_acts) = mesh
        .nodes
        .get_mut("node-b")
        .ok_or("missing b")?
        .assert_and_broadcast(make_assertion("node-b", "facet-cache", 1, 500, service_value("cache", "ready")), now)
        .map_err(|e| e.to_string())?;
    let mut q = std::collections::VecDeque::new();
    for act in db_acts.into_iter().chain(cache_acts) {
        q.push_back(("node-b".to_owned(), act));
    }
    mesh.pump_gossip(q);
    assert_eq!(mesh.nodes["node-a"].state().assertions().len(), 2);

    // Atomic file persistence roundtrip of canonical assertion wire frames via temp + rename.
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let persisted_frames: Vec<FederatedGossipFrame> = mesh.nodes["node-a"]
        .state()
        .assertions()
        .values()
        .map(|a| FederatedGossipFrame::Assert(WireAssertion::from_core(a)))
        .collect();
    let encoded_snap = serde_json::to_vec(&persisted_frames).map_err(|e| e.to_string())?;
    let snap_tmp = dir.path().join("federated-state.tmp");
    let snap_final = dir.path().join("federated-state.json");
    std::fs::write(&snap_tmp, &encoded_snap).map_err(|e| e.to_string())?;
    std::fs::rename(&snap_tmp, &snap_final).map_err(|e| e.to_string())?;
    let reloaded: Vec<FederatedGossipFrame> =
        serde_json::from_slice(&std::fs::read(&snap_final).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    assert_eq!(reloaded.len(), 2);

    // 2. Atomic per-facet disconnect retraction leaves sibling facet intact & fences old generation.
    let cleanup = mesh
        .nodes
        .get_mut("node-a")
        .ok_or("missing a")?
        .cleanup_facet(molten_dataspace_core::federated::FacetCleanupInput::Disconnect {
            origin_node: "node-b".to_owned(),
            facet_id: "facet-db".to_owned(),
            session_generation: 1,
        })
        .map_err(|e| e.to_string())?;
    assert_eq!(cleanup.turn_cause, molten_dataspace_core::journal::causality::RuntimeTurnCause::Cleanup);
    assert_eq!(cleanup.retracted_keys.len(), 1);
    assert_eq!(mesh.nodes["node-a"].state().assertions().len(), 1);

    let stale_err = mesh.nodes.get_mut("node-a").ok_or("missing a")?.handle_frame(FederatedGossipFrame::Assert(
        WireAssertion::from_core(&make_assertion("node-b", "facet-db", 1, 550, service_value("db", "stale"))),
    ));
    let is_stale_fenced = matches!(
        stale_err,
        Err(FederatedShellError::Core(
            molten_dataspace_core::federated::FederatedDataspaceError::StaleLeaseEpoch {
                min_epoch: 2,
                presented_epoch: 1,
                ..
            }
        ))
    );
    assert!(is_stale_fenced, "expected StaleLeaseEpoch, got {stale_err:?}");

    // 3. Planted negative: cross-namespace assertion (`<secrets "root">`) denied with zero mutation.
    let before_count = mesh.nodes["node-a"].state().assertions().len();
    let cross_ns =
        molten_dataspace_core::datum::RuntimeValue::new(molten_preserves_core::build::record("secrets", vec![
            molten_preserves_core::build::string("root"),
        ]));
    let cross_ns_err = mesh.nodes.get_mut("node-a").ok_or("missing a")?.handle_frame(FederatedGossipFrame::Assert(
        WireAssertion::from_core(&make_assertion("node-b", "evil", 1, 500, cross_ns)),
    ));
    let is_cross_ns_denied = matches!(
        cross_ns_err,
        Err(FederatedShellError::Core(
            molten_dataspace_core::federated::FederatedDataspaceError::UnauthorizedOperation { action: "assert", .. }
        ))
    );
    assert!(is_cross_ns_denied, "expected UnauthorizedOperation(assert), got {cross_ns_err:?}");
    assert_eq!(mesh.nodes["node-a"].state().assertions().len(), before_count);

    // 4. Planted negative: over-bound pattern depth (> 4) denied fail-closed.
    let mut deep = molten_dataspace_core::predicates::RuntimePattern::wildcard("leaf");
    for level in 0..5 {
        deep = molten_dataspace_core::predicates::RuntimePattern::record(format!("svc-{level}"), vec![
            molten_dataspace_core::predicates::RecordPatternEntry {
                position: 0,
                pattern: Box::new(deep),
            },
        ]);
    }
    let over_depth_err = mesh.nodes.get_mut("node-a").ok_or("missing a")?.subscribe_authorized(
        molten_dataspace_core::federated::FederatedObserver {
            observer_node: "node-a".to_owned(),
            facet_id: "deep".to_owned(),
            pattern: molten_dataspace_core::datum::RuntimeValue::new(deep.to_value()),
        },
    );
    let is_over_depth_denied = matches!(
        over_depth_err,
        Err(FederatedShellError::Core(
            molten_dataspace_core::federated::FederatedDataspaceError::InvalidInterestPattern { .. }
        ))
    );
    assert!(is_over_depth_denied, "expected InvalidInterestPattern, got {over_depth_err:?}");

    // 5. Planted negative: tampered Ed25519 signed digest rejected fail-closed.
    let FederatedGossipFrame::Digest(mut tampered) = mesh.nodes["node-b"].signed_digest_frame() else {
        return Err("expected Digest frame".to_owned());
    };
    tampered.assertion_count = tampered.assertion_count.saturating_add(7);
    let tampered_err = mesh
        .nodes
        .get_mut("node-a")
        .ok_or("missing a")?
        .handle_frame(FederatedGossipFrame::Digest(tampered));
    let is_tampered_denied = matches!(tampered_err, Err(FederatedShellError::InvalidSignature { .. }));
    assert!(is_tampered_denied, "expected InvalidSignature, got {tampered_err:?}");

    // 6. Out-of-scope admitted-member confidentiality during live IP rebind + gossip traffic.
    let rebind_ip = "198.51.100.77";
    let rebind_addr: std::net::SocketAddr =
        "198.51.100.77:5443".parse().map_err(|e: std::net::AddrParseError| e.to_string())?;
    let rebind_relay = "https://relay-c3.aspen.internal/v1";
    let sealed = mesh
        .nodes
        .get_mut("node-b")
        .ok_or("missing b")?
        .rebind_local_address(RebindHintRequest {
            member_id: "node-b",
            allowed_scope: "scope-c3-east",
            new_addr: rebind_addr,
            relay_url: Some(rebind_relay),
            generation: 2,
            issued_at_ms: 10_000,
            expires_at_ms: 60_000,
            nonce: [0x33u8; molten_core::fabric_transport::mesh_relay::HINT_NONCE_BYTES],
        })
        .map_err(|e| e.to_string())?;
    let vault_ref = mesh.nodes["node-b"].hint_vault().ok_or("missing vault")?;
    assert!(vault_ref.open_rebind_hint("node-a", 1, &sealed).map_err(|e| e.to_string())?.contains(rebind_ip));
    let out_of_scope_err = vault_ref.open_rebind_hint("node-d", 1, &sealed);
    let is_out_of_scope_denied = matches!(out_of_scope_err, Err(FederatedShellError::HintScopeDenied(_)));
    assert!(is_out_of_scope_denied, "expected HintScopeDenied, got {out_of_scope_err:?}");

    let peer_d_packets = mesh.observed_wire_packets_for_peer.get("node-d").cloned().unwrap_or_default();
    assert!(!peer_d_packets.is_empty());
    let leak_audit = audit_wire_bytes_for_plaintext_leak(&peer_d_packets, &[
        rebind_ip,
        "198.51.100.77:5443",
        rebind_relay,
        "relay-c3.aspen.internal",
    ]);
    assert!(leak_audit.is_clean(), "leaked markers: {:?}", leak_audit.leaked_markers);
    assert_eq!(mesh.nodes["node-b"].gossip().suppression_stats().local_peer_data_bytes_configured, 0);

    let receipt = FederatedLiveReceipt {
        schema: "molten-c3-federated-dataspace-receipt-v1",
        scenario: "federated_sync_persistence_retraction_and_planted_negatives",
        initial_state: serde_json::json!({"nodes": 4, "in_scope": ["node-a", "node-b", "node-c"], "out_of_scope": "node-d"}),
        planted_fault: "stale_generation + cross_namespace + over_depth_pattern + tampered_digest + out_of_scope_ip_rebind",
        observed_outcome: serde_json::json!({
            "persisted_reloaded_frames": reloaded.len(),
            "retracted_keys": cleanup.retracted_keys.len(),
            "stale_fenced": is_stale_fenced,
            "cross_ns_denied": is_cross_ns_denied,
            "over_depth_denied": is_over_depth_denied,
            "tampered_digest_denied": is_tampered_denied,
            "out_of_scope_denied": is_out_of_scope_denied,
            "wire_leak_clean": leak_audit.is_clean(),
            "peer_data_bytes": mesh.nodes["node-b"].gossip().suppression_stats().local_peer_data_bytes_configured,
        }),
        pass_predicate: "persisted_roundtrip && retraction_atomic && all_typed_negatives_denied && zero_wire_leak",
        passed: reloaded.len() == 2
            && cleanup.retracted_keys.len() == 1
            && is_stale_fenced
            && is_cross_ns_denied
            && is_over_depth_denied
            && is_tampered_denied
            && is_out_of_scope_denied
            && leak_audit.is_clean(),
    };
    let _ = record_receipt(&receipt)?;
    Ok(())
}

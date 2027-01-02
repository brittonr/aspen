use super::super::*;
use super::rig::*;

pub(super) type ProofResult<T> = core::result::Result<T, String>;

pub(super) struct NegativeControlVerdicts {
    pub(super) is_cross_ns_denied: bool,
    pub(super) is_over_depth_denied: bool,
    pub(super) is_tampered_denied: bool,
}

pub(super) struct RebindPrivacyVerdicts {
    pub(super) is_out_of_scope_denied: bool,
    pub(super) is_wire_leak_clean: bool,
}

pub(super) fn run_sync_and_atomic_persistence(mesh: &mut FederatedMeshHarness) -> ProofResult<usize> {
    let now = mesh.now;
    let (_, db_acts) = mesh
        .nodes
        .get_mut("node-b")
        .ok_or("missing b")?
        .assert_and_broadcast(
            make_assertion(AssertionSpec {
                node: "node-b",
                facet: "facet-db",
                generation: 1,
                expires_tick: 500,
                value: service_value("db", ServiceState("ready")),
            }),
            now,
        )
        .map_err(|e| e.to_string())?;
    let (_, cache_acts) = mesh
        .nodes
        .get_mut("node-b")
        .ok_or("missing b")?
        .assert_and_broadcast(
            make_assertion(AssertionSpec {
                node: "node-b",
                facet: "facet-cache",
                generation: 1,
                expires_tick: 500,
                value: service_value("cache", ServiceState("ready")),
            }),
            now,
        )
        .map_err(|e| e.to_string())?;
    let mut q = std::collections::VecDeque::new();
    for act in db_acts.into_iter().chain(cache_acts) {
        q.push_back(("node-b".to_owned(), act));
    }
    mesh.pump_gossip(q);
    assert_eq!(mesh.nodes["node-a"].state().assertions().len(), 2);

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
    Ok(reloaded.len())
}

pub(super) fn run_disconnect_retraction_and_stale_fence(mesh: &mut FederatedMeshHarness) -> ProofResult<(usize, bool)> {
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
        WireAssertion::from_core(&make_assertion(AssertionSpec {
            node: "node-b",
            facet: "facet-db",
            generation: 1,
            expires_tick: 550,
            value: service_value("db", ServiceState("stale")),
        })),
    ));
    let is_stale_fenced = matches!(
        stale_err,
        Err(FederatedShellError::Core(molten_dataspace_core::federated::FederatedError::StaleLeaseEpoch {
            min_epoch: 2,
            presented_epoch: 1,
            ..
        }))
    );
    assert!(is_stale_fenced, "expected StaleLeaseEpoch, got {stale_err:?}");
    Ok((cleanup.retracted_keys.len(), is_stale_fenced))
}

pub(super) fn run_planted_negative_controls(mesh: &mut FederatedMeshHarness) -> ProofResult<NegativeControlVerdicts> {
    let before_count = mesh.nodes["node-a"].state().assertions().len();
    let cross_ns =
        molten_dataspace_core::datum::RuntimeValue::new(molten_preserves_core::build::record("secrets", vec![
            molten_preserves_core::build::string("root"),
        ]));
    let cross_ns_err = mesh.nodes.get_mut("node-a").ok_or("missing a")?.handle_frame(FederatedGossipFrame::Assert(
        WireAssertion::from_core(&make_assertion(AssertionSpec {
            node: "node-b",
            facet: "evil",
            generation: 1,
            expires_tick: 500,
            value: cross_ns,
        })),
    ));
    let is_cross_ns_denied = matches!(
        cross_ns_err,
        Err(FederatedShellError::Core(molten_dataspace_core::federated::FederatedError::UnauthorizedOperation {
            action: "assert",
            ..
        }))
    );
    assert!(is_cross_ns_denied, "expected UnauthorizedOperation(assert), got {cross_ns_err:?}");
    assert_eq!(mesh.nodes["node-a"].state().assertions().len(), before_count);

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
            molten_dataspace_core::federated::FederatedError::InvalidInterestPattern { .. }
        ))
    );
    assert!(is_over_depth_denied, "expected InvalidInterestPattern, got {over_depth_err:?}");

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

    Ok(NegativeControlVerdicts {
        is_cross_ns_denied,
        is_over_depth_denied,
        is_tampered_denied,
    })
}

pub(super) fn run_rebind_confidentiality_check(mesh: &mut FederatedMeshHarness) -> ProofResult<RebindPrivacyVerdicts> {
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
    Ok(RebindPrivacyVerdicts {
        is_out_of_scope_denied,
        is_wire_leak_clean: leak_audit.is_clean(),
    })
}

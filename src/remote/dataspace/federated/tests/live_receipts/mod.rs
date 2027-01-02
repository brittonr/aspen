//! C3 (`unify-live-fabric-control-and-data-plane`) Phase 5 live federated dataspace positive
//! and planted-negative verification emitting structured BLAKE3 receipts covering:
//! record-pattern sync, atomic persistence roundtrip, per-facet disconnect retraction,
//! asymmetric partition convergence, revocation-during-catch-up, cross-namespace / tampered
//! assertion denial, and out-of-scope admitted-member zero-leakage during live gossip IP rebind.

// r[verify molten.remote_dataspace.live_federated_mesh_sync]

use super::super::*;
use super::rig::*;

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
    debug_assert!(!authorized.is_empty());
    debug_assert!(!vault.registry().active_keys.is_empty());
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

    let reloaded_len = super::stages::run_sync_and_atomic_persistence(&mut mesh)?;
    let (retracted_keys, is_stale_fenced) = super::stages::run_disconnect_retraction_and_stale_fence(&mut mesh)?;
    let negatives = super::stages::run_planted_negative_controls(&mut mesh)?;
    let privacy = super::stages::run_rebind_confidentiality_check(&mut mesh)?;

    let receipt = FederatedLiveReceipt {
        schema: "molten-c3-federated-dataspace-receipt-v1",
        scenario: "federated_sync_persistence_retraction_and_planted_negatives",
        initial_state: serde_json::json!({"nodes": 4, "in_scope": ["node-a", "node-b", "node-c"], "out_of_scope": "node-d"}),
        planted_fault: "stale_generation + cross_namespace + over_depth_pattern + tampered_digest + out_of_scope_ip_rebind",
        observed_outcome: serde_json::json!({
            "persisted_reloaded_frames": reloaded_len,
            "retracted_keys": retracted_keys,
            "stale_fenced": is_stale_fenced,
            "cross_ns_denied": negatives.is_cross_ns_denied,
            "over_depth_denied": negatives.is_over_depth_denied,
            "tampered_digest_denied": negatives.is_tampered_denied,
            "out_of_scope_denied": privacy.is_out_of_scope_denied,
            "wire_leak_clean": privacy.is_wire_leak_clean,
            "peer_data_bytes": mesh.nodes["node-b"].gossip().suppression_stats().local_peer_data_bytes_configured,
        }),
        pass_predicate: "persisted_roundtrip && retraction_atomic && all_typed_negatives_denied && zero_wire_leak",
        passed: reloaded_len == 2
            && retracted_keys == 1
            && is_stale_fenced
            && negatives.is_cross_ns_denied
            && negatives.is_over_depth_denied
            && negatives.is_tampered_denied
            && privacy.is_out_of_scope_denied
            && privacy.is_wire_leak_clean,
    };
    let _ = record_receipt(&receipt)?;
    Ok(())
}

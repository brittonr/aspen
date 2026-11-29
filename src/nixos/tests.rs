use super::*;
use crate::preserves_rail::*;

fn local_ref(name: &str) -> String {
    content_ref_from_bytes(name.as_bytes())
}

#[test]
fn vm_test_run_receipts_bind_topology_and_nodes() {
    let topology = topology_value(&NixosVmTopologyInput {
        nodes: &["node_a".to_string(), "node_b".to_string()],
        package_ref: "store:/nix/store/example-molten",
        package_path: "/nix/store/example-molten",
        network: "nixos-test-private",
        nix_inputs: &["self:locked".to_string()],
        caveats: &["vm evidence is platform evidence only".to_string()],
    })
    .expect("topology");
    let topology_ref = canonical_hash(&topology).expect("topology ref");
    let startup_ref = local_ref("startup");
    let health_ref = local_ref("health");
    let loop_ref = local_ref("loop");
    let heartbeat_ref = local_ref("heartbeat");
    let node = node_evidence_value(&NixosVmNodeEvidenceInput {
        node: "node_a",
        state_root: "/var/lib/molten",
        identity_receipt_ref: None,
        startup_receipt_ref: &startup_ref,
        health_receipt_ref: &health_ref,
        control_loop_receipt_ref: &loop_ref,
        heartbeat_receipt_ref: &heartbeat_ref,
        shutdown_receipt_ref: None,
        log_refs: &[local_ref("log")],
    })
    .expect("node evidence");
    let node_ref = canonical_hash(&node).expect("node ref");
    let run = test_run_value(&NixosVmTestRunInput {
        decision: "pass",
        topology_ref: &topology_ref,
        scenario: "phase1-node-service",
        fault_profile: "none",
        node_evidence_refs: &[node_ref],
        child_workflow_refs: &[],
        replay_status: "non-replayable-vm-observations",
        diagnostics: &[],
        log_refs: &[],
        caveats: &["does-not-grant-authority".to_string()],
    })
    .expect("test run");
    let text = to_text(&run).expect("render");
    assert!(text.contains("nixos-vm-test-run-v1"));
    assert!(text.contains("terminal-output-diagnostic-only"));
}

#[test]
fn vm_test_run_binds_framed_stream_and_network_diagnostic_child_refs() {
    let topology = topology_value(&NixosVmTopologyInput {
        nodes: &["node_a".to_string(), "node_b".to_string()],
        package_ref: "store:/nix/store/example-molten",
        package_path: "/nix/store/example-molten",
        network: "nixos-test-private",
        nix_inputs: &["self:locked".to_string()],
        caveats: &["vm evidence is platform evidence only".to_string()],
    })
    .expect("topology");
    let topology_ref = canonical_hash(&topology).expect("topology ref");
    let node_ref = local_ref("node-evidence");
    let framed_ref = local_ref("iroh-framed-envelope-receipt");
    let diagnostics_ref = local_ref("network-diagnostics-report");
    let metrics_ref = local_ref("metrics-snapshot");
    let run = test_run_value(&NixosVmTestRunInput {
        decision: "pass",
        topology_ref: &topology_ref,
        scenario: "phase1-framed-stream-diagnostics",
        fault_profile: "none",
        node_evidence_refs: &[node_ref],
        child_workflow_refs: &[framed_ref.clone(), diagnostics_ref.clone(), metrics_ref.clone()],
        replay_status: "non-replayable-vm-observations",
        diagnostics: &["live stream observations are diagnostic unless separately recorded".to_string()],
        log_refs: &[],
        caveats: &["does-not-grant-authority".to_string()],
    })
    .expect("test run");
    let text = to_text(&run).expect("render");
    assert!(text.contains(&framed_ref));
    assert!(text.contains(&diagnostics_ref));
    assert!(text.contains(&metrics_ref));
    assert!(text.contains("vm-evidence-does-not-grant-authority"));
}

#[test]
fn vm_network_control_probe_records_supported_and_unavailable_backends() {
    // r[verify molten.testing.nixos_vm_fault_injection.network_control_probe]
    let supported = network_control_probe_value(&NixosVmNetworkControlProbeInput {
        backend: "test-driver-network",
        target_link: "node_a->node_b",
        topology_ref: &local_ref("topology"),
        host_support: "supported",
        cleanup_strategy: "restore-link-state",
        diagnostics: &[],
        caveats: &["network fault support is host scoped".to_string()],
    })
    .expect("supported network probe");
    let unavailable = network_control_probe_value(&NixosVmNetworkControlProbeInput {
        backend: "none",
        target_link: "node_a->node_b",
        topology_ref: &local_ref("topology"),
        host_support: "unavailable",
        cleanup_strategy: "no-op",
        diagnostics: &["no-network-control-backend".to_string()],
        caveats: &["unavailable network support is not pass evidence".to_string()],
    })
    .expect("unavailable network probe");
    let supported_text = to_text(&supported).expect("render supported probe");
    let unavailable_text = to_text(&unavailable).expect("render unavailable probe");

    assert!(supported_text.contains("nixos-vm-network-control-probe-v1"));
    assert!(supported_text.contains("restore-link-state"));
    assert!(unavailable_text.contains("unavailable-is-not-pass-evidence"));
    assert!(unavailable_text.contains("no-network-control-backend"));
}

include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/nixos/shardtests.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/nixos/shardaggtests.rs"));

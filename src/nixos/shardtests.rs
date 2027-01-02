use super::*;

// VM shard and aggregate tests over receipts from real in-process node lifecycles.
// Local wrappers shadow both glob-imported `record`/`sequence`/`string` helpers.
pub(super) fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::codec::record(label, fields)
}

pub(super) fn sequence(values: Vec<IoValue>) -> IoValue {
    crate::codec::sequence(values)
}

pub(super) fn string(value: impl AsRef<str>) -> IoValue {
    crate::codec::string(value)
}

pub(super) const SHARD_NODES: [&str; 2] = ["node_a", "node_b"];

/// One node's evidence plus the canonical receipts its in-process lifecycle actually emitted.
pub(super) struct ObservedNode {
    pub(super) _root: crate::test_support::ProcessWorkspace,
    pub(super) node_id: String,
    pub(super) evidence: IoValue,
    pub(super) receipts: Vec<IoValue>,
    pub(super) loop_receipt: IoValue,
}

pub(super) fn observed_node(node: &str) -> ObservedNode {
    let root = crate::test_support::process_workspace(&format!("nixos-vm-shard-{node}")).expect("node workspace");
    let node_id = format!("node:{node}");
    let init = crate::daemon_core::init_local(&crate::daemon_core::InitInput {
        state_root: &root,
        node_id: &node_id,
    })
    .expect("init node");
    let run = crate::daemon_core::run_local_fixture_for_tests(&crate::daemon_core::RunInput { state_root: &root })
        .expect("run node");
    let status =
        crate::daemon_core::status_local(&crate::daemon_core::StatusInput { state_root: &root }).expect("node status");
    let control = crate::daemon_core::run_control_loop(&crate::daemon_core::ControlLoopInput {
        state_root: &root,
        max_requests: 1,
    })
    .expect("control loop");
    let identity_ref = canonical_hash(&init.identity_receipt_value).expect("identity ref");
    debug_assert!(!node.is_empty());
    debug_assert!(!identity_ref.is_empty());
    let evidence = observed_evidence(node, Some(&identity_ref), &[
        &run.startup_value,
        &status.health_value,
        &control.loop_receipt_value,
        &control.heartbeat_receipt_value,
    ]);
    ObservedNode {
        _root: root,
        node_id,
        evidence,
        loop_receipt: control.loop_receipt_value.clone(),
        receipts: vec![
            init.identity_receipt_value,
            run.startup_value,
            status.health_value,
            control.loop_receipt_value,
            control.heartbeat_receipt_value,
        ],
    }
}

/// Node evidence naming `lifecycle` = [startup, health, control loop, heartbeat] receipts.
pub(super) fn observed_evidence(node: &str, identity_ref: Option<&str>, lifecycle: &[&IoValue; 4]) -> IoValue {
    let refs = lifecycle.map(|value| canonical_hash(value).expect("lifecycle ref"));
    node_evidence_value(&NixosVmNodeEvidenceInput {
        node,
        state_root: "/var/lib/molten",
        identity_receipt_ref: identity_ref,
        startup_receipt_ref: &refs[0],
        health_receipt_ref: &refs[1],
        control_loop_receipt_ref: &refs[2],
        heartbeat_receipt_ref: &refs[3],
        shutdown_receipt_ref: None,
        log_refs: &[local_ref(&format!("{node}-run-log"))],
    })
    .expect("node evidence")
}

pub(super) fn shard_topology() -> IoValue {
    topology_value(&NixosVmTopologyInput {
        nodes: &SHARD_NODES.map(str::to_string),
        package_ref: "store:/nix/store/example-molten",
        package_path: "/nix/store/example-molten",
        network: "nixos-test-private",
        nix_inputs: &[],
        caveats: &["vm evidence is platform integration evidence only".to_string()],
    })
    .expect("topology")
}

pub(super) fn shard_test_run(
    topology: &IoValue,
    node_evidence: &[IoValue],
    child_refs: &[String],
    decision: &str,
) -> IoValue {
    let node_refs = node_evidence.iter().map(|value| canonical_hash(value).expect("node ref")).collect::<Vec<_>>();
    test_run_value(&NixosVmTestRunInput {
        decision,
        topology_ref: &canonical_hash(topology).expect("topology ref"),
        scenario: "two-node-admitted-lifecycle",
        fault_profile: "none",
        node_evidence_refs: &node_refs,
        child_workflow_refs: child_refs,
        replay_status: "non-replayable-vm-observations",
        diagnostics: &[],
        log_refs: &[local_ref("vm-log")],
        caveats: &["vm evidence does not grant authority or policy trust".to_string()],
    })
    .expect("test run")
}

pub(super) struct Peer<'a>(pub(super) &'a str);
pub(super) struct Envelope<'a>(pub(super) &'a str);
pub(super) struct Verdict<'a>(pub(super) &'a str);

/// Live send receipt shape (`node-control-live-send-receipt-v1`, 13 fields) from `from` to `to`.
pub(super) fn live_send_receipt(
    from: &str,
    to: Peer<'_>,
    envelope_ref: Envelope<'_>,
    decision: Verdict<'_>,
) -> IoValue {
    let to = to.0;
    record("node-control-live-send-receipt-v1", vec![
        string(NODE_CONTROL_LIVE_SEND_RECEIPT_SCHEMA),
        record("decision", vec![string(decision.0)]),
        record("transport", vec![string("iroh-gossip")]),
        record("topic", vec![string("molten.control.ingress")]),
        record("from-peer", vec![string(from)]),
        record("to-node", vec![string(to)]),
        record("receiver-ticket", vec![string(local_ref(&format!("{to}-ticket")))]),
        record("receiver-endpoint", vec![string(format!("{to}-endpoint"))]),
        record("receiver-addresses", vec![sequence(Vec::new())]),
        record("envelope", vec![string(envelope_ref.0)]),
        record("transport-receipt", vec![record("none", Vec::new())]),
        record("diagnostics", vec![sequence(Vec::new())]),
        record("checks", vec![sequence(Vec::new())]),
    ])
}
/// Live receive transport receipt shape (`node-control-live-transport-receipt-v1`, 11 fields).
pub(super) fn live_receive_receipt(node: &str, envelope_ref: Envelope<'_>, decision: Verdict<'_>) -> IoValue {
    record("node-control-live-transport-receipt-v1", vec![
        string(NODE_CONTROL_LIVE_TRANSPORT_RECEIPT_SCHEMA),
        record("operation", vec![string("receive")]),
        record("decision", vec![string(decision.0)]),
        record("transport", vec![string("iroh-gossip")]),
        record("topic", vec![string("molten.control.ingress")]),
        record("node", vec![string(node)]),
        record("delivered-from", vec![record("none", Vec::new())]),
        record("envelope", vec![string(envelope_ref.0)]),
        record("ingress-receipt", vec![record("none", Vec::new())]),
        record("diagnostics", vec![sequence(Vec::new())]),
        record("checks", vec![sequence(Vec::new())]),
    ])
}
pub(super) struct ShardCase {
    pub(super) nodes: Vec<ObservedNode>,
    pub(super) topology: IoValue,
    pub(super) node_evidence: Vec<IoValue>,
    pub(super) node_receipts: Vec<IoValue>,
    pub(super) transport: Vec<IoValue>,
    pub(super) children: Vec<IoValue>,
    pub(super) test_run: IoValue,
}
pub(super) fn observed_shard_case() -> ShardCase {
    let nodes = SHARD_NODES.map(observed_node).into_iter().collect::<Vec<_>>();
    let topology = shard_topology();
    let node_evidence = nodes.iter().map(|node| node.evidence.clone()).collect::<Vec<_>>();
    let node_receipts = nodes.iter().flat_map(|node| node.receipts.clone()).collect::<Vec<_>>();
    let envelope = local_ref("cross-node-envelope");
    let transport = vec![
        live_send_receipt(&nodes[0].node_id, Peer(&nodes[1].node_id), Envelope(&envelope), Verdict("pass")),
        live_receive_receipt(&nodes[1].node_id, Envelope(&envelope), Verdict("pass")),
    ];
    let children = vec![nodes[0].loop_receipt.clone()];
    let child_refs = vec![canonical_hash(&children[0]).expect("child ref")];
    let test_run = shard_test_run(&topology, &node_evidence, &child_refs, "pass");
    debug_assert_eq!(nodes.len(), SHARD_NODES.len());
    debug_assert_eq!(node_evidence.len(), nodes.len());
    ShardCase {
        nodes,
        topology,
        node_evidence,
        node_receipts,
        transport,
        children,
        test_run,
    }
}

pub(super) fn shard_input<'a>(
    case: &'a ShardCase,
    logs: &'a [String],
    caveats: &'a [String],
) -> NixosVmShardRunInput<'a> {
    NixosVmShardRunInput {
        shard_id: "nixos-vm-multinode",
        topology_value: &case.topology,
        node_evidence_values: &case.node_evidence,
        node_receipt_values: &case.node_receipts,
        transport_values: &case.transport,
        test_run_value: &case.test_run,
        child_artifact_values: &case.children,
        expected_nodes: &[],
        diagnostic_log_refs: logs,
        unavailable: false,
        caveats,
    }
}

pub(super) fn shard_logs() -> Vec<String> {
    vec![local_ref("vm-log")]
}

pub(super) fn shard_caveats() -> Vec<String> {
    vec!["VM shard evidence is platform-scoped".to_string()]
}

pub(super) fn has(diagnostics: &[String], expected: &str) -> bool {
    diagnostics.iter().any(|item| item.starts_with(expected))
}

#[test]
pub(super) fn vm_shard_run_derives_pass_from_observed_node_receipts() {
    // r[verify molten.evidence_gates.vm_shard_derived_decision_only]
    // r[verify molten.testing.nixos_vm_multinode.sharded_checks]
    // r[verify molten.testing.vm_shard_scope.synthetic_metadata_boundary]
    let case = observed_shard_case();
    let (logs, caveats) = (shard_logs(), shard_caveats());
    let shard = evaluate_vm_shard_run(&shard_input(&case, &logs, &caveats)).expect("VM shard");
    let rendered = to_text(&shard.value).expect("render VM shard");

    assert_eq!(shard.decision, "pass", "{:?}", shard.diagnostics);
    assert_eq!(shard.evidence_scope, NIXOS_VM_SCOPE_EXECUTABLE_VM);
    assert!(shard.shard_ref.starts_with("blake3:"));
    assert!(rendered.contains("molten.testing.nixos-vm.shard-run.v2"));
    assert!(rendered.contains(&shard.derivation_ref));
    assert!(rendered.contains(&canonical_hash(&case.transport[0]).expect("send ref")));
    assert!(rendered.contains(&canonical_hash(&case.transport[1]).expect("receive ref")));
    assert!(!rendered.contains("claimed-decision"));
}

/// The startup, health, control-loop and heartbeat receipts a node's lifecycle emitted.
pub(super) fn lifecycle(node: &ObservedNode) -> [&IoValue; 4] {
    [
        &node.receipts[1],
        &node.receipts[2],
        &node.receipts[3],
        &node.receipts[4],
    ]
}

#[test]
pub(super) fn vm_shard_run_binds_each_node_identity_to_its_startup() {
    // r[verify molten.evidence_gates.vm_shard_derived_decision_only]
    let mut case = observed_shard_case();
    let (logs, caveats) = (shard_logs(), shard_caveats());
    case.node_evidence[1] = observed_evidence("node_b", None, &lifecycle(&case.nodes[1]));
    let anonymous = evaluate_vm_shard_run(&shard_input(&case, &logs, &caveats)).expect("VM shard");
    assert_eq!(anonymous.decision, "deny");
    assert_eq!(anonymous.evidence_scope, NIXOS_VM_SCOPE_DIAGNOSTIC_ONLY);
    assert!(has(&anonymous.diagnostics, "vm-shard-node-identity-unobserved:node_b"));

    // node_b claims node_a's identity: it is bound to another startup and counted twice.
    let node_a_identity = canonical_hash(&case.nodes[0].receipts[0]).expect("node_a identity");
    case.node_evidence[1] = observed_evidence("node_b", Some(&node_a_identity), &lifecycle(&case.nodes[1]));
    let borrowed = evaluate_vm_shard_run(&shard_input(&case, &logs, &caveats)).expect("VM shard");
    assert_eq!(borrowed.decision, "deny");
    assert!(has(&borrowed.diagnostics, "vm-shard-node-identity-startup-mismatch:node_b"));
    assert!(has(&borrowed.diagnostics, "vm-shard-node-identity-reused:node:node_a"));
    assert!(has(&borrowed.diagnostics, "vm-shard-node-receipt-reused:identity:node_a:node_b"));
}

#[test]
pub(super) fn vm_shard_run_denies_one_node_counted_as_two() {
    // r[verify molten.evidence_gates.vm_shard_derived_decision_only]
    let mut case = observed_shard_case();
    let (logs, caveats) = (shard_logs(), shard_caveats());
    let node_a = &case.nodes[0];
    let identity = canonical_hash(&node_a.receipts[0]).expect("identity ref");
    case.node_evidence[1] = observed_evidence("node_b", Some(&identity), &lifecycle(node_a));
    case.node_receipts = node_a.receipts.clone();
    let child_ref = canonical_hash(&case.children[0]).expect("child");
    case.test_run = shard_test_run(&case.topology, &case.node_evidence, &[child_ref], "pass");
    let shard = evaluate_vm_shard_run(&shard_input(&case, &logs, &caveats)).expect("VM shard");
    assert_eq!(shard.decision, "deny", "one node's receipts under two names must not pass");
    assert_eq!(shard.evidence_scope, NIXOS_VM_SCOPE_DIAGNOSTIC_ONLY);
    for kind in ["identity", "startup", "health", "control-loop", "heartbeat"] {
        assert!(has(&shard.diagnostics, &format!("vm-shard-node-receipt-reused:{kind}:node_a:node_b")), "{kind}");
    }
    assert!(has(&shard.diagnostics, "vm-shard-node-identity-reused:node:node_a"));
}

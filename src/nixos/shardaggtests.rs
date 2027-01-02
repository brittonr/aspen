use super::shardtests::*;
use super::*;

// VM shard transport, child-decision and aggregate admission tests (fixtures in shardtests.rs).

#[test]
fn vm_shard_run_requires_live_cross_node_transport() {
    // r[verify molten.evidence_gates.vm_shard_derived_decision_only]
    // r[verify molten.evidence_gates.flake_checks_canonical_non_circular]
    let mut case = observed_shard_case();
    let (logs, caveats) = (shard_logs(), shard_caveats());
    let (node_a, node_b) = (case.nodes[0].node_id.clone(), case.nodes[1].node_id.clone());
    let envelope = local_ref("cross-node-envelope");
    let cases = [
        (Vec::new(), "vm-shard-cross-node-transport-unobserved"),
        (
            vec![live_receive_receipt(&node_b, Envelope(&envelope), Verdict("pass"))],
            "vm-shard-cross-node-transport-unobserved",
        ),
        (
            vec![
                live_send_receipt(&node_b, Peer(&node_b), Envelope(&envelope), Verdict("pass")),
                live_receive_receipt(&node_b, Envelope(&envelope), Verdict("pass")),
            ],
            "vm-shard-transport-loopback:node:node_b",
        ),
        (
            vec![
                live_send_receipt(&node_a, Peer(&node_b), Envelope(&envelope), Verdict("pass")),
                live_receive_receipt(&node_b, Envelope(&local_ref("other-envelope")), Verdict("pass")),
            ],
            "vm-shard-transport-envelope-mismatch",
        ),
        (
            vec![
                live_send_receipt(&node_a, Peer(&node_b), Envelope(&envelope), Verdict("deny")),
                live_receive_receipt(&node_b, Envelope(&envelope), Verdict("pass")),
            ],
            "vm-shard-transport-send-not-pass",
        ),
        (
            vec![
                live_send_receipt("peer:external", Peer(&node_b), Envelope(&envelope), Verdict("pass")),
                live_receive_receipt(&node_b, Envelope(&envelope), Verdict("pass")),
            ],
            "vm-shard-transport-sender-unobserved:peer:external",
        ),
        (
            vec![
                live_send_receipt(&node_a, Peer(&node_b), Envelope(&envelope), Verdict("pass")),
                parse_text("<dry-run \"apply\">").expect("text"),
            ],
            "vm-shard-transport-receipt-not-canonical:",
        ),
    ];
    for (transport, expected) in cases {
        case.transport = transport;
        let shard = evaluate_vm_shard_run(&shard_input(&case, &logs, &caveats)).expect("VM shard");
        assert_eq!(shard.decision, "deny", "{expected}");
        assert_eq!(shard.evidence_scope, NIXOS_VM_SCOPE_DIAGNOSTIC_ONLY, "{expected}");
        assert!(has(&shard.diagnostics, expected), "{expected}: {:?}", shard.diagnostics);
    }
}

#[test]
fn vm_shard_run_denies_children_without_a_passing_decision() {
    // r[verify molten.evidence_gates.vm_shard_derived_decision_only]
    // r[verify molten.testing.vm_shard_scope.aggregate_scope_denial]
    let mut case = observed_shard_case();
    let (logs, caveats) = (shard_logs(), shard_caveats());
    let opaque = parse_text("<opaque-child-receipt \"no decision here\">").expect("opaque child");
    let denied = shard_test_run(&case.topology, &case.node_evidence, &[local_ref("failed-op")], "deny");
    let refs = [&opaque, &denied].map(|value| canonical_hash(value).expect("child ref"));
    case.test_run = shard_test_run(&case.topology, &case.node_evidence, &refs, "pass");
    case.children = vec![opaque, denied];
    let shard = evaluate_vm_shard_run(&shard_input(&case, &logs, &caveats)).expect("VM shard");
    assert_eq!(shard.decision, "deny", "the test run's claimed pass cannot override its children");
    assert!(has(&shard.diagnostics, &format!("vm-shard-child-decision-undecodable:{}", refs[0])));
    assert!(has(&shard.diagnostics, &format!("vm-shard-child-receipt-not-pass:{}:deny", refs[1])));

    let case = observed_shard_case();
    let mut input = shard_input(&case, &logs, &caveats);
    input.unavailable = true;
    let unavailable = evaluate_vm_shard_run(&input).expect("VM shard");
    assert_eq!(unavailable.decision, "deny");
    assert_eq!(unavailable.evidence_scope, NIXOS_VM_SCOPE_DIAGNOSTIC_ONLY);
    assert!(has(&unavailable.diagnostics, "vm-shard-unavailable:nixos-vm-multinode"));

    let node_a_receipts = case.node_receipts[..5].to_vec();
    let mut input = shard_input(&case, &logs, &caveats);
    input.node_receipt_values = &node_a_receipts;
    let missing = evaluate_vm_shard_run(&input).expect("VM shard");
    assert_eq!(missing.decision, "deny");
    assert!(has(&missing.diagnostics, "vm-shard-node-startup-unobserved:node_b"));

    let bare = evaluate_vm_shard_run(&shard_input(&case, &[], &[])).expect("VM shard");
    assert!(has(&bare.diagnostics, "vm-shard-missing-diagnostic-log:nixos-vm-multinode"));
    assert!(has(&bare.diagnostics, "vm-shard-missing-caveat:nixos-vm-multinode"));
}

fn aggregate_over(case: &ShardCase, shards: &[IoValue], required: &[String]) -> NixosVmAggregateReceipt {
    evaluate_vm_aggregate(&NixosVmAggregateInput {
        topology_ref: &canonical_hash(&case.topology).expect("topology ref"),
        package_ref: "store:/nix/store/example-molten",
        manifest_ref: &local_ref("manifest"),
        required_shard_ids: required,
        shard_values: shards,
        caveats: &["aggregate indexes derived shard receipts only".to_string()],
    })
    .expect("VM aggregate")
}

/// The claimed-pass layout `molten test nixos-vm shard-run --claimed-decision pass` used to mint.
fn legacy_claimed_pass_shard(case: &ShardCase, with_obsolete_fields: bool) -> IoValue {
    let (claimed, fixture) = if with_obsolete_fields {
        ("claimed-decision", "scenario-fixture")
    } else {
        ("validation", "test-run")
    };
    debug_assert!(!claimed.is_empty());
    debug_assert!(!fixture.is_empty());
    super::shardtests::record("nixos-vm-shard-run-v1", vec![
        super::shardtests::string("molten.testing.nixos-vm.shard-run.v1"),
        super::shardtests::record("decision", vec![super::shardtests::string("pass")]),
        super::shardtests::record(claimed, vec![super::shardtests::string("pass")]),
        super::shardtests::record("shard", vec![super::shardtests::string("nixos-vm-multinode")]),
        super::shardtests::record(fixture, vec![super::shardtests::string(local_ref("scenario-nixos-vm-smoke"))]),
        super::shardtests::record("topology", vec![super::shardtests::string(
            canonical_hash(&case.topology).expect("topology ref"),
        )]),
        super::shardtests::record("package", vec![super::shardtests::string(local_ref("package"))]),
        super::shardtests::record("evidence-scope", vec![super::shardtests::string(NIXOS_VM_SCOPE_EXECUTABLE_VM)]),
        super::shardtests::record("node-evidence", vec![super::shardtests::sequence(vec![super::shardtests::string(
            local_ref("node"),
        )])]),
        super::shardtests::record("children", vec![super::shardtests::sequence(vec![super::shardtests::string(
            local_ref("child"),
        )])]),
        super::shardtests::record("diagnostic-logs", vec![super::shardtests::sequence(vec![
            super::shardtests::string(local_ref("log")),
        ])]),
        super::shardtests::record("unavailable", vec![crate::codec::false_value()]),
        super::shardtests::record("diagnostics", vec![super::shardtests::sequence(Vec::new())]),
        super::shardtests::record("caveats", vec![super::shardtests::sequence(vec![super::shardtests::string(
            "fixture",
        )])]),
        super::shardtests::record("checks", vec![super::shardtests::sequence(Vec::new())]),
    ])
}

/// Replaces field `index` of a shard and, when `rederive`, recomputes its derivation ref.
fn forged_shard(shard: &IoValue, index: usize, replacement: IoValue, rederive: bool) -> IoValue {
    let fields = shard.collect_simple_record("nixos-vm-shard-run-v1", Some(18)).expect("shard fields");
    let mut fields = fields.fields_iter().map(value_to_iovalue).collect::<Vec<_>>();
    fields[index] = replacement;
    if rederive {
        let derivation = super::shardtests::record("nixos-vm-shard-derivation-v1", vec![super::shardtests::sequence(
            fields[..17].to_vec(),
        )]);
        fields[17] = super::shardtests::record("derivation", vec![super::shardtests::string(
            canonical_hash(&derivation).expect("derivation"),
        )]);
    }
    super::shardtests::record("nixos-vm-shard-run-v1", fields)
}

#[test]
fn vm_aggregate_admits_only_derived_shards() {
    // r[verify molten.evidence_gates.vm_shard_derived_decision_only]
    // r[verify molten.testing.nixos_vm_multinode.shard_aggregate]
    // r[verify molten.testing.vm_shard_scope.aggregate_scope_denial]
    let case = observed_shard_case();
    let (logs, caveats) = (shard_logs(), shard_caveats());
    let passing = evaluate_vm_shard_run(&shard_input(&case, &logs, &caveats)).expect("passing shard");
    let required = vec!["nixos-vm-multinode".to_string()];
    let pass = aggregate_over(&case, std::slice::from_ref(&passing.value), &required);
    assert_eq!(pass.decision, "pass", "{:?}", pass.diagnostics);
    assert!(to_text(&pass.value).expect("render").contains(&passing.shard_ref));

    let mut input = shard_input(&case, &logs, &caveats);
    input.unavailable = true;
    let unavailable = evaluate_vm_shard_run(&input).expect("unavailable shard");
    let both = ["nixos-vm-multinode".to_string(), "nixos-vm-fault".to_string()];
    let deny = aggregate_over(&case, std::slice::from_ref(&unavailable.value), &both);
    assert_eq!(deny.decision, "deny");
    for expected in [
        "vm-aggregate-missing-shard:nixos-vm-fault",
        "vm-aggregate-denied-shard:nixos-vm-multinode",
        "vm-aggregate-unavailable-shard:nixos-vm-multinode",
        "vm-aggregate-non-executable-platform-scope:diagnostic-only",
    ] {
        assert!(has(&deny.diagnostics, expected), "{expected}");
    }

    let forged_inputs = [
        (legacy_claimed_pass_shard(&case, true), "vm-aggregate-obsolete-shard-field:claimed-decision:"),
        (legacy_claimed_pass_shard(&case, false), "vm-aggregate-legacy-shard-layout:"),
        (parse_text("<vm-aggregate-fixture \"shard\">").expect("fixture"), "vm-aggregate-not-a-shard-run:"),
        (
            forged_shard(
                &unavailable.value,
                1,
                super::shardtests::record("decision", vec![super::shardtests::string("pass")]),
                false,
            ),
            "vm-aggregate-shard-derivation-mismatch:",
        ),
        (
            forged_shard(
                &unavailable.value,
                1,
                super::shardtests::record("decision", vec![super::shardtests::string("pass")]),
                true,
            ),
            "vm-aggregate-shard-inconsistent:",
        ),
        (
            forged_shard(
                &passing.value,
                10,
                super::shardtests::record("transport", vec![super::shardtests::sequence(Vec::new())]),
                true,
            ),
            "vm-aggregate-shard-inconsistent:",
        ),
        (
            forged_shard(
                &passing.value,
                9,
                super::shardtests::record("claimed-decision", vec![super::shardtests::string("pass")]),
                true,
            ),
            "vm-aggregate-obsolete-shard-field:claimed-decision:",
        ),
    ];
    for (shard, expected) in forged_inputs {
        let denied = aggregate_over(&case, &[shard], &required);
        assert_eq!(denied.decision, "deny", "{expected}");
        assert!(has(&denied.diagnostics, expected), "{expected}: {:?}", denied.diagnostics);
        assert!(has(&denied.diagnostics, "vm-aggregate-missing-shard:nixos-vm-multinode"), "{expected}");
    }
}

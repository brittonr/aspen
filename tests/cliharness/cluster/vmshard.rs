use crate::suite::support::*;

fn write_cli_preserves(path: &std::path::Path, value: &preserves::IOValue) -> CliResult<()> {
    std::fs::write(path, molten::codec::to_text(value)?)?;
    Ok(())
}

/// Ref-only VM inputs: nothing here names an observed node or child receipt.
struct SyntheticVmInputs {
    topology_ref: String,
    topology: std::path::PathBuf,
    node_evidence: Vec<std::path::PathBuf>,
    test_run: std::path::PathBuf,
    log: std::path::PathBuf,
}

fn synthetic_node_evidence(dir: &std::path::Path, node: &str) -> CliResult<(std::path::PathBuf, String)> {
    let evidence = molten::machine::node_evidence_value(&molten::machine::NixosVmNodeEvidenceInput {
        node,
        state_root: "/var/lib/molten",
        identity_receipt_ref: None,
        startup_receipt_ref: &cli_vm_ref(&format!("{node}-startup")),
        health_receipt_ref: &cli_vm_ref(&format!("{node}-health")),
        control_loop_receipt_ref: &cli_vm_ref(&format!("{node}-loop")),
        heartbeat_receipt_ref: &cli_vm_ref(&format!("{node}-heartbeat")),
        shutdown_receipt_ref: None,
        log_refs: &[cli_vm_ref(&format!("{node}-log"))],
    })?;
    let path = dir.join(format!("{node}-evidence.preserves"));
    write_cli_preserves(&path, &evidence)?;
    Ok((path, molten::codec::canonical_hash(&evidence)?))
}

fn write_synthetic_vm_inputs(dir: &std::path::Path) -> CliResult<SyntheticVmInputs> {
    let nodes = ["node_a".to_string(), "node_b".to_string()];
    let topology_value = molten::machine::topology_value(&molten::machine::NixosVmTopologyInput {
        nodes: &nodes,
        package_ref: "store:/nix/store/example-molten",
        package_path: "/nix/store/example-molten",
        network: "nixos-test-private",
        nix_inputs: &[],
        caveats: &["CLI shard fixture is synthetic".to_string()],
    })?;
    let topology = dir.join("topology.preserves");
    write_cli_preserves(&topology, &topology_value)?;
    let evidence = nodes.iter().map(|node| synthetic_node_evidence(dir, node)).collect::<CliResult<Vec<_>>>()?;
    let node_refs = evidence.iter().map(|(_, reference)| reference.clone()).collect::<Vec<_>>();
    let topology_ref = molten::codec::canonical_hash(&topology_value)?;
    let test_run_value = molten::machine::test_run_value(&molten::machine::NixosVmTestRunInput {
        decision: "pass",
        topology_ref: &topology_ref,
        scenario: "cli-synthetic",
        fault_profile: "none",
        node_evidence_refs: &node_refs,
        child_workflow_refs: &[cli_vm_ref("child-receipt")],
        replay_status: "synthetic",
        diagnostics: &[],
        log_refs: &[cli_vm_ref("diagnostic-log")],
        caveats: &["CLI shard fixture is synthetic".to_string()],
    })?;
    let test_run = dir.join("test-run.preserves");
    write_cli_preserves(&test_run, &test_run_value)?;
    let log = dir.join("vm.log");
    std::fs::write(&log, "decision=pass\n")?;
    debug_assert!(!topology_ref.is_empty());
    debug_assert_eq!(evidence.len(), nodes.len());
    Ok(SyntheticVmInputs {
        topology_ref,
        topology,
        node_evidence: evidence.into_iter().map(|(path, _)| path).collect(),
        test_run,
        log,
    })
}

fn run_synthetic_shard(
    inputs: &SyntheticVmInputs,
    shard: &std::path::Path,
    extra: &[&str],
) -> CliResult<std::process::Output> {
    let mut command = molten_cmd();
    command
        .args([
            "test",
            "nixos-vm",
            "shard-run",
            "--shard-id",
            "nixos-vm-live-control",
            "--topology",
        ])
        .arg(&inputs.topology)
        .args(["--test-run"])
        .arg(&inputs.test_run)
        .args(["--log"])
        .arg(&inputs.log)
        .args(["--caveat", "CLI shard receipt is synthetic", "--out"])
        .arg(shard)
        .args(extra);
    for path in &inputs.node_evidence {
        command.args(["--node-evidence"]).arg(path);
    }
    debug_assert!(!inputs.node_evidence.is_empty());
    debug_assert!(inputs.topology.is_file());
    Ok(command.output()?)
}

/// Synthetic refs stand in for VM execution: the derived shard must deny and the removed
/// `--claimed-decision` flag must not parse.
// r[verify molten.evidence_gates.vm_shard_derived_decision_only]
#[test]
fn cli_nixos_vm_shard_run_derives_denial_from_unobserved_synthetic_inputs() -> CliResult<()> {
    let dir = temp_dir("cli-nixos-vm-shards")?;
    let inputs = write_synthetic_vm_inputs(&dir)?;
    let shard = dir.join("shard.preserves");

    let claimed = run_synthetic_shard(&inputs, &shard, &["--claimed-decision", "pass"])?;
    assert_failure(&claimed, "shard-run no longer accepts a claimed decision");
    assert!(stderr(&claimed).contains("--claimed-decision"));

    let derived = run_synthetic_shard(&inputs, &shard, &[])?;
    assert_failure(&derived, "synthetic shard inputs deny");
    let shard_text = molten::codec::to_text(&read_preserves(&shard)?)?;
    assert!(shard_text.contains("nixos-vm-shard-run-v1"));
    assert!(shard_text.contains("decision \"deny\""));
    assert!(shard_text.contains("evidence-scope \"diagnostic-only\""));
    assert!(shard_text.contains("vm-shard-node-startup-unobserved:node_a"));
    assert!(shard_text.contains("vm-shard-child-receipt-unobserved:"));

    let aggregate = dir.join("aggregate.preserves");
    let aggregate_output = molten_cmd()
        .args(["test", "nixos-vm", "aggregate", "--topology-ref"])
        .arg(&inputs.topology_ref)
        .args(["--package-ref", "store:/nix/store/example-molten", "--manifest-ref"])
        .arg(cli_vm_ref("manifest"))
        .args(["--required-shard-id", "nixos-vm-live-control", "--shard"])
        .arg(&shard)
        .args([
            "--caveat",
            "CLI aggregate receipt indexes child shard evidence only",
            "--out",
        ])
        .arg(&aggregate)
        .output()?;
    assert_failure(&aggregate_output, "aggregate over a denied diagnostic-only shard denies");
    let aggregate_text = molten::codec::to_text(&read_preserves(&aggregate)?)?;
    assert!(aggregate_text.contains("nixos-vm-multinode-aggregate-v1"));
    assert!(aggregate_text.contains("decision \"deny\""));
    assert!(aggregate_text.contains("vm-aggregate-denied-shard:nixos-vm-live-control"));

    // A shard minted by the removed `--claimed-decision pass` path is never admitted.
    let legacy = dir.join("legacy-shard.preserves");
    std::fs::write(&legacy, legacy_claimed_pass_shard_text(&inputs.topology_ref))?;
    let legacy_aggregate = dir.join("legacy-aggregate.preserves");
    let legacy_output = molten_cmd()
        .args(["test", "nixos-vm", "aggregate", "--topology-ref"])
        .arg(&inputs.topology_ref)
        .args(["--package-ref", "store:/nix/store/example-molten", "--manifest-ref"])
        .arg(cli_vm_ref("manifest"))
        .args(["--required-shard-id", "nixos-vm-live-control", "--shard"])
        .arg(&legacy)
        .args(["--caveat", "legacy shard replay", "--out"])
        .arg(&legacy_aggregate)
        .output()?;
    assert_failure(&legacy_output, "aggregate denies a legacy claimed-pass shard");
    let legacy_text = molten::codec::to_text(&read_preserves(&legacy_aggregate)?)?;
    assert!(legacy_text.contains("vm-aggregate-obsolete-shard-field:claimed-decision:"));
    assert!(legacy_text.contains("vm-aggregate-missing-shard:nixos-vm-live-control"));
    Ok(())
}

fn legacy_claimed_pass_shard_text(topology_ref: &str) -> String {
    let child = cli_vm_ref("child-receipt");
    format!(
        "<nixos-vm-shard-run-v1 \"molten.testing.nixos-vm.shard-run.v1\" <decision \"pass\"> \
         <claimed-decision \"pass\"> <shard \"nixos-vm-live-control\"> <scenario-fixture \"{child}\"> \
         <topology \"{topology_ref}\"> <package \"{child}\"> <evidence-scope \"executable-vm\"> \
         <node-evidence [\"{child}\"]> <children [\"{child}\"]> <diagnostic-logs [\"{child}\"]> \
         <unavailable #f> <diagnostics []> <caveats [\"fixture\"]> <checks []>>"
    )
}

fn cli_vm_ref(label: &str) -> String {
    molten::codec::content_ref_from_bytes(label.as_bytes())
}

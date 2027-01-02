// r[impl molten.testing.receipt_first_cluster_harness.cli_receipt_surface]
pub(super) fn harness_run(input: super::args::HarnessRun) -> molten::failures::Result<()> {
    let node_binary = input.node_binary.map_or_else(std::env::current_exe, Ok)?;
    let execution = molten::cluster_harness::execute(&molten::cluster_harness::ExecutionInput {
        fixture_path: input.fixture,
        state_root: input.state_root,
        output_directory: input.run_dir,
        node_binary,
        source_trust: input.source_trust,
        child_timeout_ms: input.child_timeout_ms,
        force: input.force,
    })?;
    println!(
        "cluster harness run decision={} parent={} verification={} run_dir={}",
        execution.decision,
        execution.parent_ref,
        execution.verification_ref,
        execution.output_directory.display()
    );
    if let Some(bundle_ref) = &execution.failure_bundle_ref {
        println!("cluster harness failure_bundle={bundle_ref} evidence_scope=diagnostic-only");
    }
    if execution.decision != "pass" {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "cluster harness run denied: {}",
            execution.diagnostics.join(",")
        )));
    }
    debug_assert_eq!(execution.decision, "pass");
    debug_assert!(!execution.verification_ref.is_empty());
    Ok(())
}

// r[impl molten.testing.receipt_first_cluster_harness.run_artifact_directory]
pub(super) fn harness_verify(input: super::args::HarnessVerify) -> molten::failures::Result<()> {
    let verification = molten::cluster_harness::verify_run_directory(&input.run_dir)?;
    println!(
        "cluster harness verify decision={} index={} verification={} run_dir={}",
        verification.decision,
        verification.index_ref,
        verification.receipt.verification_ref,
        input.run_dir.display()
    );
    if verification.decision != "pass" {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "cluster harness verification denied: {}",
            verification.receipt.diagnostics.join(",")
        )));
    }
    Ok(())
}

// r[impl molten.fabric_transport.distinct_process_evidence]
pub(super) fn fabric_transport_run(input: super::args::FabricTransportRun) -> molten::failures::Result<()> {
    let process_binary = input.process_binary.map_or_else(std::env::current_exe, Ok)?;
    let execution =
        molten::cluster_harness::execute_distinct_process_run(&molten::cluster_harness::DistinctProcessRunInput {
            run_directory: input.run_dir,
            process_binary,
            child_timeout_ms: input.child_timeout_ms,
            force: input.force,
            request_ref: molten::cluster_harness::DEFAULT_DISTINCT_PROCESS_REQUEST_REF.to_string(),
            payload: molten::cluster_harness::DEFAULT_DISTINCT_PROCESS_PAYLOAD.to_vec(),
        })?;
    println!(
        "fabric transport distinct-process run decision={} parent={} verification={} run_dir={}",
        execution.decision,
        execution.parent_ref,
        execution.verification_ref,
        execution.run_directory.display()
    );
    if execution.decision != "pass" {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "fabric transport distinct-process run denied: {}",
            execution.diagnostics.join(",")
        )));
    }
    debug_assert_eq!(execution.decision, "pass");
    debug_assert!(!execution.verification_ref.is_empty());
    Ok(())
}

// r[impl molten.fabric_transport.distinct_process_evidence]
pub(super) fn fabric_transport_verify(input: super::args::FabricTransportVerify) -> molten::failures::Result<()> {
    let verification = molten::cluster_harness::verify_distinct_process_run(&input.run_dir)?;
    println!(
        "fabric transport distinct-process verify decision={} parent={} verification={} run_dir={}",
        verification.decision,
        verification.parent_ref,
        verification.verification_ref,
        input.run_dir.display()
    );
    if verification.decision != "pass" {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "fabric transport distinct-process verification denied: {}",
            verification.diagnostics.join(",")
        )));
    }
    Ok(())
}

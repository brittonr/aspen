use super::*;

// r[impl molten.testing.receipt_first_cluster_harness.run_artifact_directory]
pub fn verify_run_directory(run_directory: &std::path::Path) -> crate::failures::Result<RunDirectoryVerification> {
    use std::io::Read as _;

    let index_path = run_directory.join(RUN_INDEX_FILE);
    let mut index_text = String::new();
    std::fs::File::open(&index_path)
        .map_err(crate::failures::Failure::from)?
        .take(MAX_RUN_INDEX_BYTES as u64 + 1)
        .read_to_string(&mut index_text)
        .map_err(crate::failures::Failure::from)?;
    let entries = parse_run_index(&index_text)?;
    let index_ref = content_ref_for_text(TextDomain(TEXT_ARTIFACT_DOMAIN), &index_text);
    let mut assessment = assess_indexed_run_directory(run_directory, &entries);
    let expected_receipt = run_verification_value(&index_ref, &assessment)?;
    let companion_path = run_directory.join(VERIFICATION_FILE);
    if assessment.decision == molten_core::cluster_harness::RUN_DIRECTORY_PASS {
        match read_preserves_path(&companion_path) {
            Ok(companion) if companion == expected_receipt.value => {}
            Ok(_) => add_verification_companion_diagnostic(&mut assessment, CompanionDiagnostic {
                diagnostic: "cluster-run-verification-companion-mismatch",
                observed: "mismatched",
            }),
            Err(_) => add_verification_companion_diagnostic(&mut assessment, CompanionDiagnostic {
                diagnostic: "cluster-run-verification-companion-missing",
                observed: "missing",
            }),
        }
    }
    let receipt = run_verification_value(&index_ref, &assessment)?;
    debug_assert!(!index_ref.is_empty());
    debug_assert_eq!(receipt.decision, assessment.decision);
    Ok(RunDirectoryVerification {
        decision: receipt.decision.clone(),
        index_ref,
        receipt,
    })
}

pub(super) fn validate_execution_input(input: &ExecutionInput) -> crate::failures::Result<()> {
    if input.child_timeout_ms == 0 || input.child_timeout_ms > MAX_CLUSTER_CHILD_TIMEOUT_MS {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "cluster child timeout must be between 1 and {MAX_CLUSTER_CHILD_TIMEOUT_MS} milliseconds"
        )));
    }
    for (label, path) in [
        ("fixture", &input.fixture_path),
        ("state root", &input.state_root),
        ("output directory", &input.output_directory),
        ("node binary", &input.node_binary),
    ] {
        if path.as_os_str().is_empty() {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "cluster harness requires explicit {label}"
            )));
        }
    }
    if input.state_root == input.output_directory
        || input.state_root.starts_with(&input.output_directory)
        || input.output_directory.starts_with(&input.state_root)
    {
        return Err(crate::failures::Failure::invalid_harness(
            "cluster harness state root and output directory must be isolated",
        ));
    }
    debug_assert!(input.child_timeout_ms > 0);
    debug_assert_ne!(input.state_root, input.output_directory);
    Ok(())
}

pub(super) fn prepare_output_roots(input: &ExecutionInput) -> crate::failures::Result<()> {
    for path in [&input.state_root, &input.output_directory] {
        if path.exists() {
            if !input.force {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "cluster harness path already exists: {}; pass --force to replace it",
                    path.display()
                )));
            }
            std::fs::remove_dir_all(path).map_err(crate::failures::Failure::from)?;
        }
        std::fs::create_dir_all(path).map_err(crate::failures::Failure::from)?;
    }
    Ok(())
}

pub(super) fn expected_artifact_kinds() -> Vec<String> {
    molten_core::cluster_harness::REQUIRED_CLUSTER_RUN_ARTIFACT_KINDS
        .iter()
        .map(|kind| (*kind).to_string())
        .collect()
}

pub(super) fn caveats() -> Vec<String> {
    vec![
        "local multiprocess evidence is not VM or production evidence".to_string(),
        "diagnostic logs are adjuncts and cannot replace canonical receipts".to_string(),
        "node lifecycle observations do not establish distributed consensus or live transport correctness".to_string(),
    ]
}

pub(super) struct LocalPlanRefs<'a> {
    pub(super) fixture_ref: &'a str,
    pub(super) command_plan_ref: &'a str,
}

pub(super) fn local_plan_input(
    plan: &crate::cluster::Plan,
    refs: LocalPlanRefs<'_>,
    expected_kinds: &[String],
    caveats: &[String],
) -> crate::multinode_core::LocalMultiprocessPlanInput {
    crate::multinode_core::LocalMultiprocessPlanInput {
        fixture_ref: refs.fixture_ref.to_string(),
        nodes: plan
            .nodes
            .iter()
            .map(|node| crate::multinode_core::LocalProcessNodePlan {
                node_id: node.node_id.clone(),
                state_root_handle: format!("state-root:{}", node.path_component),
                transport_handle: format!("local-process:{}", node.path_component),
            })
            .collect(),
        command_plan_ref: refs.command_plan_ref.to_string(),
        expected_receipt_refs: expected_kinds
            .iter()
            .map(|kind| content_ref_for_text(TextDomain(EXPECTED_ARTIFACT_DOMAIN), kind))
            .collect(),
        cleanup_policy: CLEANUP_POLICY.to_string(),
        caveats: caveats.to_vec(),
    }
}

#[derive(Clone, Copy)]
pub(super) struct PhaseStep<'a> {
    pub(super) input: &'a ExecutionInput,
    pub(super) plan: &'a crate::cluster::Plan,
    pub(super) phase: &'a str,
}

pub(super) fn execute_phase_for_nodes<F>(
    step: PhaseStep<'_>,
    executions: &mut impl crate::bounded::VecSink<ChildExecution>,
    artifacts: &mut impl crate::bounded::VecSink<PreparedArtifact>,
    arguments: F,
) -> crate::failures::Result<bool>
where
    F: Fn(&crate::cluster::NodePlan) -> Vec<std::ffi::OsString>,
{
    let PhaseStep { input, plan, phase } = step;
    let mut is_passed = true;
    for node in &plan.nodes {
        let execution = execute_child(input, node, phase, arguments(node))?;
        is_passed &= execution.succeeded;
        let relative_path = format!("children/processes/{phase}-{}.preserves", node.path_component);
        push_artifact(
            artifacts,
            ArtifactDescriptor {
                relative_path: &relative_path,
                kind: CHILD_PROCESS_KIND,
            },
            execution.value.clone(),
        )?;
        executions.push_item(execution);
    }
    Ok(is_passed)
}

pub(super) fn execute_phase_for_nodes_reverse<F>(
    step: PhaseStep<'_>,
    executions: &mut impl crate::bounded::VecSink<ChildExecution>,
    artifacts: &mut impl crate::bounded::VecSink<PreparedArtifact>,
    arguments: F,
) -> crate::failures::Result<bool>
where
    F: Fn(&crate::cluster::NodePlan) -> Vec<std::ffi::OsString>,
{
    let PhaseStep { input, plan, phase } = step;
    let mut is_passed = true;
    for node in plan.nodes.iter().rev() {
        let execution = execute_child(input, node, phase, arguments(node))?;
        is_passed &= execution.succeeded;
        let relative_path = format!("children/processes/{phase}-{}.preserves", node.path_component);
        push_artifact(
            artifacts,
            ArtifactDescriptor {
                relative_path: &relative_path,
                kind: CHILD_PROCESS_KIND,
            },
            execution.value.clone(),
        )?;
        executions.push_item(execution);
    }
    Ok(is_passed)
}

pub(super) fn execute_child(
    input: &ExecutionInput,
    node: &crate::cluster::NodePlan,
    phase: &str,
    arguments: Vec<std::ffi::OsString>,
) -> crate::failures::Result<ChildExecution> {
    let mut command = std::process::Command::new(&input.node_binary);
    command.args(&arguments).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            return finalize_child_execution(input, node, phase, ChildProcessObservation {
                exit_code: None,
                stdout: String::new(),
                stderr: format!("spawn failed: {error}"),
                timed_out: false,
                orphaned: false,
                succeeded: false,
            });
        }
    };
    let (is_timed_out, is_orphaned, process_error) = wait_for_child_exit(&mut child, input.child_timeout_ms)?;
    debug_assert!(!phase.is_empty());
    debug_assert!(input.child_timeout_ms > 0);
    match child.wait_with_output() {
        Ok(output) => {
            let is_process_status_ok = process_error.is_none();
            let stderr = process_error.map_or_else(
                || String::from_utf8_lossy(&output.stderr).into_owned(),
                |error| format!("{error}\n{}", String::from_utf8_lossy(&output.stderr)),
            );
            finalize_child_execution(input, node, phase, ChildProcessObservation {
                exit_code: output.status.code(),
                stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                stderr,
                timed_out: is_timed_out,
                orphaned: is_orphaned,
                succeeded: output.status.success() && !is_timed_out && !is_orphaned && is_process_status_ok,
            })
        }
        Err(error) => finalize_child_execution(input, node, phase, ChildProcessObservation {
            exit_code: None,
            stdout: String::new(),
            stderr: format!("child wait failed: {error}"),
            timed_out: is_timed_out,
            orphaned: true,
            succeeded: false,
        }),
    }
}

fn wait_for_child_exit(
    child: &mut std::process::Child,
    child_timeout_ms: u64,
) -> crate::failures::Result<(bool, bool, Option<String>)> {
    let mut deadline =
        crate::fabric_time::SupervisionDeadline::after(std::time::Duration::from_millis(child_timeout_ms))?;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return Ok((false, false, None)),
            Ok(None) => {}
            Err(error) => {
                return Ok((false, child.kill().is_err(), Some(format!("child status failed: {error}"))));
            }
        }
        if deadline.is_expired()? {
            return Ok((true, child.kill().is_err(), None));
        }
        std::thread::sleep(std::time::Duration::from_millis(CHILD_POLL_INTERVAL_MS));
    }
}

pub(super) struct ChildProcessObservation {
    pub(super) exit_code: Option<i32>,
    pub(super) stdout: String,
    pub(super) stderr: String,
    pub(super) timed_out: bool,
    pub(super) orphaned: bool,
    pub(super) succeeded: bool,
}

use super::*;

pub(super) fn finalize_child_execution(
    input: &ExecutionInput,
    node: &crate::cluster::NodePlan,
    phase: &str,
    observation: ChildProcessObservation,
) -> crate::failures::Result<ChildExecution> {
    let log = format!(
        "phase={phase}\nnode={}\nsuccess={}\ntimed_out={}\norphaned={}\nexit_code={}\nstdout:\n{}\nstderr:\n{}",
        node.node_id,
        observation.succeeded,
        observation.timed_out,
        observation.orphaned,
        observation.exit_code.map_or_else(|| "none".to_string(), |code| code.to_string()),
        observation.stdout,
        observation.stderr,
    );
    let log_path = input.output_directory.join(format!("logs/{phase}-{}.log", node.path_component));
    if let Some(parent) = log_path.parent() {
        std::fs::create_dir_all(parent).map_err(crate::failures::Failure::from)?;
    }
    std::fs::write(&log_path, &log).map_err(crate::failures::Failure::from)?;
    let diagnostic_log_ref = content_ref_for_text(TextDomain(TEXT_ARTIFACT_DOMAIN), &log);
    let command_profile_ref =
        content_ref_for_text(TextDomain(COMMAND_PROFILE_DOMAIN), &format!("{phase}:{}", node.node_id));
    let value = child_process_value(&ChildProcessInput {
        node_id: node.node_id.clone(),
        phase: phase.to_string(),
        command_profile_ref,
        diagnostic_log_ref,
        exit_code: observation.exit_code,
        timed_out: observation.timed_out,
        orphaned: observation.orphaned,
        succeeded: observation.succeeded,
    })?;
    let process_ref = crate::codec::canonical_hash(&value)?;
    debug_assert!(!process_ref.is_empty());
    debug_assert!(!phase.is_empty());
    let diagnostic = if observation.succeeded {
        None
    } else {
        Some(format!("cluster-harness-child-failed:{phase}:{}", node.node_id))
    };
    Ok(ChildExecution {
        node_id: node.node_id.clone(),
        phase: phase.to_string(),
        process_ref,
        value,
        succeeded: observation.succeeded,
        timed_out: observation.timed_out,
        orphaned: observation.orphaned,
        diagnostic,
    })
}

pub(super) fn collect_child_diagnostics(
    executions: &[ChildExecution],
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) {
    diagnostics.extend_items(executions.iter().filter_map(|child| child.diagnostic.clone()));
}

pub(super) fn capture_node_artifacts(
    node: &crate::cluster::NodePlan,
    artifacts: &mut impl crate::bounded::VecSink<PreparedArtifact>,
    child_receipt_refs: &mut impl crate::bounded::VecSink<String>,
) -> crate::failures::Result<NodeArtifacts> {
    let mut observed = NodeArtifacts::default();
    for (file, assign) in [
        ("config.preserves", NodeArtifactField::Config),
        ("identity-receipt.preserves", NodeArtifactField::Identity),
        ("startup-receipt.preserves", NodeArtifactField::Startup),
        ("cluster-harness-workflow.preserves", NodeArtifactField::Workflow),
        ("cluster-harness-heartbeat.preserves", NodeArtifactField::Heartbeat),
        ("health-receipt.preserves", NodeArtifactField::Health),
        ("status-control-receipt.preserves", NodeArtifactField::Control),
        ("shutdown-receipt.preserves", NodeArtifactField::Shutdown),
        ("stop-control-receipt.preserves", NodeArtifactField::StopControl),
    ] {
        let source = node.state_root.join(file);
        if !source.exists() {
            continue;
        }
        let value = read_preserves_path(&source)?;
        let reference = crate::codec::canonical_hash(&value)?;
        let kind = crate::journal::artifact_kind(&value);
        let relative = format!("children/receipts/{}/{file}", node.path_component);
        push_artifact(
            artifacts,
            ArtifactDescriptor {
                relative_path: &relative,
                kind,
            },
            value,
        )?;
        child_receipt_refs.push_item(reference.clone());
        observed.assign(assign, reference);
    }
    debug_assert!(!node.node_id.is_empty());
    debug_assert!(!node.path_component.is_empty());
    Ok(observed)
}

#[derive(Debug, Clone, Copy)]
#[octet::sealed_enum]
enum NodeArtifactField {
    Config,
    Identity,
    Startup,
    Workflow,
    Heartbeat,
    Health,
    Control,
    Shutdown,
    StopControl,
}

impl NodeArtifacts {
    fn assign(&mut self, field: NodeArtifactField, reference: String) {
        match field {
            NodeArtifactField::Config => self.config_ref = Some(reference),
            NodeArtifactField::Identity => self.identity_ref = Some(reference),
            NodeArtifactField::Startup => self.startup_ref = Some(reference),
            NodeArtifactField::Workflow => self.workflow_ref = Some(reference),
            NodeArtifactField::Heartbeat => self.heartbeat_ref = Some(reference),
            NodeArtifactField::Health => self.health_ref = Some(reference),
            NodeArtifactField::Control => self.control_ref = Some(reference),
            NodeArtifactField::Shutdown => self.shutdown_ref = Some(reference),
            NodeArtifactField::StopControl => self.stop_control_ref = Some(reference),
        }
    }

    pub(super) fn complete(&self) -> bool {
        self.config_ref.is_some()
            && self.identity_ref.is_some()
            && self.startup_ref.is_some()
            && self.workflow_ref.is_some()
            && self.heartbeat_ref.is_some()
            && self.health_ref.is_some()
            && self.control_ref.is_some()
            && self.shutdown_ref.is_some()
            && self.stop_control_ref.is_some()
    }
}

pub(super) struct LifecycleArtifacts {
    pub(super) lifecycle_ref: String,
    pub(super) lifecycle_value: IoValue,
    pub(super) drift_ref: String,
    pub(super) drift_value: IoValue,
}

pub(super) struct LifecycleArtifactsInput<'a> {
    pub(super) fixture_ref: &'a str,
    pub(super) node_ids: &'a [String],
    pub(super) nodes: &'a [NodeArtifacts],
    pub(super) child_executions: &'a [ChildExecution],
    pub(super) diagnostics: &'a [String],
    pub(super) phases_passed: bool,
    pub(super) caveats: &'a [String],
}

pub(super) fn build_lifecycle_artifacts(
    input: LifecycleArtifactsInput<'_>,
) -> crate::failures::Result<LifecycleArtifacts> {
    let is_complete = input.phases_passed
        && input.nodes.len() == input.node_ids.len()
        && input.nodes.iter().all(NodeArtifacts::complete);
    let (lifecycle_value, drift_summary) = if is_complete {
        let phase = |name: &str| crate::cluster::LifecyclePhaseObservation {
            phase: name.to_string(),
            decision: molten_core::cluster_harness::RUN_DIRECTORY_PASS.to_string(),
            receipt_refs: input
                .child_executions
                .iter()
                .filter(|child| child.phase == name)
                .map(|child| child.process_ref.clone())
                .collect(),
        };
        let lifecycle_input = crate::cluster::LifecycleRunInput {
            workflow_id: WORKFLOW_ID.to_string(),
            manifest_ref: input.fixture_ref.to_string(),
            ordered_node_ids: input.node_ids.to_vec(),
            phases: vec![
                phase("init"),
                phase("start"),
                phase("workflow"),
                phase("status"),
                phase("stop"),
            ],
            node_summaries: lifecycle_node_summaries(input.fixture_ref, input.node_ids, input.nodes)?,
            already_running_refs: Vec::new(),
            stop_order: input.node_ids.iter().rev().cloned().collect(),
            diagnostics: input.diagnostics.to_vec(),
            caveats: input.caveats.to_vec(),
        };
        let lifecycle = crate::cluster::build_lifecycle_run_receipt(&lifecycle_input)?;
        (lifecycle.value, crate::cluster::lifecycle_drift_summary(&lifecycle_input)?)
    } else {
        let mut unavailable = input.diagnostics.to_vec();
        unavailable.push("cluster-harness-lifecycle-evidence-incomplete".to_string());
        unavailable.sort();
        unavailable.dedup();
        let lifecycle = unavailable_lifecycle_value(input.fixture_ref, input.node_ids, &unavailable, input.caveats)?;
        let summary = crate::drift_core::ReceiptSummary {
            workflow: WORKFLOW_ID.to_string(),
            fields: vec![crate::drift_core::ReceiptField {
                path: "lifecycle-status".to_string(),
                value: molten_core::cluster_harness::RUN_DIRECTORY_DENY.to_string(),
                is_ref: false,
            }],
        };
        (lifecycle, summary)
    };
    let lifecycle_ref = crate::codec::canonical_hash(&lifecycle_value)?;
    let drift_value = drift_summary_value(&drift_summary)?;
    let drift_ref = crate::codec::canonical_hash(&drift_value)?;
    debug_assert!(!lifecycle_ref.is_empty());
    debug_assert!(!drift_ref.is_empty());
    Ok(LifecycleArtifacts {
        lifecycle_ref,
        lifecycle_value,
        drift_ref,
        drift_value,
    })
}

pub(super) fn lifecycle_node_summaries(
    fixture_ref: &str,
    node_ids: &[String],
    nodes: &[NodeArtifacts],
) -> crate::failures::Result<Vec<crate::cluster::LifecycleNodeSummary>> {
    node_ids
        .iter()
        .zip(nodes)
        .map(|(node_id, node)| {
            let config_ref = node
                .config_ref
                .clone()
                .ok_or_else(|| crate::failures::Failure::invalid_harness("complete cluster node has no config ref"))?;
            Ok(crate::cluster::LifecycleNodeSummary {
                node_id: node_id.clone(),
                manifest_ref: fixture_ref.to_string(),
                config_ref,
                identity_ref: node.identity_ref.clone(),
                startup_ref: node.startup_ref.clone(),
                health_ref: node.health_ref.clone(),
                queue_ref: None,
                control_ref: node.control_ref.clone(),
                heartbeat_ref: node.heartbeat_ref.clone(),
                shutdown_ref: node.shutdown_ref.clone(),
                stop_control_ref: node.stop_control_ref.clone(),
                already_running_ref: None,
            })
        })
        .collect::<crate::failures::Result<Vec<_>>>()
}

pub(super) struct CleanupObservation {
    pub(super) removed_ticket_refs: Vec<String>,
    pub(super) remaining_ticket_paths: Vec<String>,
    pub(super) succeeded: bool,
}

pub(super) fn cleanup_state_roots(plan: &crate::cluster::Plan) -> crate::failures::Result<CleanupObservation> {
    let mut ticket_paths = Vec::new();
    for node in &plan.nodes {
        collect_ticket_paths(&node.state_root, &node.state_root, &mut ticket_paths)?;
    }
    let mut removed_ticket_refs = Vec::with_capacity(ticket_paths.len());
    let mut is_succeeded = true;
    for path in &ticket_paths {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        removed_ticket_refs.push(content_ref_for_text(TextDomain(TEXT_ARTIFACT_DOMAIN), &text));
        if std::fs::remove_file(path).is_err() {
            is_succeeded = false;
        }
    }
    let mut remaining = Vec::new();
    for node in &plan.nodes {
        collect_ticket_paths(&node.state_root, &node.state_root, &mut remaining)?;
    }
    let remaining_ticket_paths = remaining.into_iter().map(|path| path.display().to_string()).collect::<Vec<_>>();
    debug_assert_eq!(removed_ticket_refs.len(), ticket_paths.len());
    debug_assert!(remaining_ticket_paths.len() <= ticket_paths.len());
    Ok(CleanupObservation {
        removed_ticket_refs,
        succeeded: is_succeeded && remaining_ticket_paths.is_empty(),
        remaining_ticket_paths,
    })
}

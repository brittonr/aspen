use super::super::*;

pub(in super::super) fn evidence_summary(value: &IoValue) -> Option<String> {
    if let Ok(evidence) = parse_nix_dogfood_evidence(value) {
        return Some(format!(
            "operator Nix dogfood evidence ref={} output={} report={} release_gate={} nextest={} (summary is non-normative)",
            evidence.evidence_ref,
            evidence.output_path,
            evidence.report_ref,
            evidence.release_gate_ref,
            evidence.nextest_check_path
        ));
    }
    if let Ok(receipt) = parse_nix_dogfood_verify_receipt(value) {
        return Some(format!(
            "operator Nix dogfood verify receipt ref={} decision={} evidence={} report={} release_gate={} diagnostics={} (summary is non-normative)",
            receipt.receipt_ref,
            receipt.decision,
            receipt.evidence_ref,
            receipt.report_ref,
            receipt.release_gate_ref,
            receipt.diagnostics.len()
        ));
    }
    if let Ok(bundle) = parse_release_evidence_bundle(value) {
        return Some(format!(
            "operator release evidence bundle ref={} schema={} output={} report={} release_gate={} nix_verify={} members={} (summary is non-normative)",
            bundle.bundle_ref,
            bundle.schema_ref,
            bundle.output_path,
            bundle.report_ref,
            bundle.release_gate_ref,
            bundle.nix_verify_ref,
            bundle.member_refs.len()
        ));
    }
    if let Ok(receipt) = parse_release_evidence_bundle_verify_receipt(value) {
        return Some(format!(
            "operator release evidence bundle verify receipt ref={} decision={} bundle={} report={} release_gate={} diagnostics={} (summary is non-normative)",
            receipt.receipt_ref,
            receipt.decision,
            receipt.bundle_ref,
            receipt.report_ref,
            receipt.release_gate_ref,
            receipt.diagnostics.len()
        ));
    }
    None
}

pub(in super::super) fn promotion_summary(value: &IoValue) -> Option<String> {
    if let Ok(receipt) = parse_release_promotion_gate_receipt(value) {
        return Some(format!(
            "operator release promotion gate receipt ref={} decision={} bundle_verify={} key={} source={} octet={} cairn={} diagnostics={} (summary is non-normative)",
            receipt.receipt_ref,
            receipt.decision,
            receipt.bundle_verify_ref,
            receipt.selected_key_ref,
            receipt.source_ref,
            receipt.octet_ref,
            receipt.cairn_ref,
            receipt.diagnostics.len()
        ));
    }
    if let Ok(summary) = parse_release_promotion_summary(value) {
        return Some(format!(
            "operator release promotion summary ref={} decision={} promotion={} signed={} key={} source={} octet={} cairn={} diagnostics={} (summary is non-normative)",
            summary.summary_ref,
            summary.decision,
            summary.promotion_ref,
            summary.signed_envelope_ref,
            summary.signed_key_ref,
            summary.source_ref,
            summary.octet_ref,
            summary.cairn_ref,
            summary.diagnostics.len()
        ));
    }
    None
}

pub(in super::super) fn export_summary(value: &IoValue) -> Option<String> {
    if let Ok(manifest) = parse_release_export_manifest(value) {
        return Some(format!(
            "operator release export manifest ref={} promotion_summary={} members={} (summary is non-normative)",
            manifest.manifest_ref,
            manifest.promotion_summary_ref,
            manifest.member_refs.len()
        ));
    }
    if let Ok(receipt) = parse_release_export_verify_receipt(value) {
        return Some(format!(
            "operator release export verify receipt ref={} decision={} manifest={} promotion_summary={} diagnostics={} (summary is non-normative)",
            receipt.receipt_ref,
            receipt.decision,
            receipt.manifest_ref,
            receipt.promotion_summary_ref,
            receipt.diagnostics.len()
        ));
    }
    None
}

pub(in super::super) struct StepCheckpointInput<'a> {
    pub(in super::super) name: &'a str,
    pub(in super::super) request_ref: Option<&'a str>,
    pub(in super::super) receipt_ref: Option<&'a str>,
    pub(in super::super) result_ref: Option<&'a str>,
    pub(in super::super) decision: &'a str,
    pub(in super::super) replay_status: &'a str,
    pub(in super::super) mandatory: bool,
    pub(in super::super) artifact_refs: &'a [String],
    pub(in super::super) diagnostics: &'a [String],
    pub(in super::super) state_root_ref: &'a str,
}

#[derive(Debug, Default)]
pub(in super::super) struct StepCheckpointBuffers {
    pub(in super::super) steps: Vec<IoValue>,
    pub(in super::super) checkpoints: Vec<IoValue>,
}

pub(in super::super) fn push_step_checkpoint(
    buffers: &mut StepCheckpointBuffers,
    input: StepCheckpointInput<'_>,
) -> Result<()> {
    let step = operator_step_value(&OperatorStepInput {
        name: input.name,
        request_ref: input.request_ref,
        receipt_ref: input.receipt_ref,
        decision: input.decision,
        replay_status: input.replay_status,
        mandatory: input.mandatory,
        artifact_refs: input.artifact_refs,
        diagnostics: input.diagnostics,
    })?;
    let step_ref = crate::codec::canonical_hash(&step)?;
    let sequence = usize_to_u64(buffers.checkpoints.len(), "operator checkpoint sequence")?;
    let checkpoint = operator_checkpoint_value(&OperatorCheckpointInput {
        workflow_id: LOCAL_NODE_WORKFLOW_ID,
        sequence,
        step_ref: &step_ref,
        request_ref: input.request_ref,
        receipt_ref: input.receipt_ref,
        result_ref: input.result_ref,
        state_root_ref: input.state_root_ref,
    })?;
    buffers.steps.push_limited_value(step, MAX_OPERATOR_STEPS, "operator steps")?;
    buffers.checkpoints.push_limited_value(checkpoint, MAX_OPERATOR_STEPS, "operator checkpoints")
}

pub(in super::super) fn dirty_state_report(state_root_ref: &str, diagnostic: String) -> Result<LocalNodeDogfoodRun> {
    let diagnostics = vec![diagnostic];
    let mut step_checkpoints = StepCheckpointBuffers::default();
    push_step_checkpoint(&mut step_checkpoints, StepCheckpointInput {
        name: "clean-state",
        request_ref: Some(state_root_ref),
        receipt_ref: None,
        result_ref: None,
        decision: "deny",
        replay_status: "deterministic",
        mandatory: true,
        artifact_refs: &[],
        diagnostics: &diagnostics,
        state_root_ref,
    })?;
    let policy_refs = vec![dogfood_ref("operator-policy")?];
    let capability_refs = vec![dogfood_ref("operator-capability")?];
    let resource_refs = vec![dogfood_ref("operator-resource")?];
    let workflow_value = operator_workflow_value(&OperatorWorkflowInput {
        workflow_id: LOCAL_NODE_WORKFLOW_ID,
        steps: &step_checkpoints.steps,
        policy_refs: &policy_refs,
        capability_refs: &capability_refs,
        resource_refs: &resource_refs,
        replay_profile: "deterministic",
    })?;
    let report_value = dogfood_report_value(&DogfoodReportInput {
        workflow_value: &workflow_value,
        checkpoint_values: &step_checkpoints.checkpoints,
        gate_receipt_refs: &[],
        repro_bundle_refs: &[],
        final_state_ref: state_root_ref,
        diagnostics: &[],
    })?;
    let report = parse_dogfood_report(&report_value)?;
    let StepCheckpointBuffers { steps, checkpoints } = step_checkpoints;
    Ok(LocalNodeDogfoodRun {
        decision: report.decision,
        workflow_ref: crate::codec::canonical_hash(&workflow_value)?,
        workflow_value,
        step_values: steps,
        checkpoint_values: checkpoints,
        report_ref: report.report_ref,
        report_value,
        release_gate_ref: None,
        release_gate_value: None,
        replay_verify_ref: None,
        replay_verify_value: None,
        replay_index_ref: None,
        replay_index_value: None,
        ledger_import_receipt_refs: Vec::new(),
    })
}

pub(in super::super) fn resolve_identity(
    state_root: &Path,
    policy_refs: &[String],
) -> Result<crate::credential::Resolution> {
    let mut config = crate::credential::Config::new("node:dogfood-local", state_root.join("identity"));
    config.policy_refs = policy_refs.to_vec();
    crate::credential::resolve(&config)
}

pub(in super::super) fn start_node(
    identity: &crate::credential::Identity,
    identity_receipt_ref: &str,
    policy_refs: &[String],
    capability_refs: &[String],
    resource_refs: &[String],
) -> Result<crate::kernel::NodeRuntimeStart> {
    let adapter_bindings = crate::kernel::REQUIRED_RUNTIME_ADAPTERS
        .iter()
        .map(|adapter| {
            let profile_ref = dogfood_ref(&format!("adapter:{adapter}"))?;
            crate::kernel::node_adapter_binding(crate::kernel::NodeAdapterBindingInput {
                name: adapter,
                profile_ref: &profile_ref,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let state_root_ref = dogfood_ref("node-state-root")?;
    let effects_ref = dogfood_ref("effect-profile")?;
    let config_value = crate::kernel::node_config_value(&crate::kernel::ConfigValueInput {
        identity_ref: &identity.identity_ref,
        state_root_ref: &state_root_ref,
        adapters: &adapter_bindings,
        policy_refs,
        capability_refs,
        resource_refs,
        effect_profile_refs: &[effects_ref],
    })?;
    let fixture_gate = dogfood_fixture_gate()?;
    crate::kernel::start_node_runtime_with_unqualified_fixture_gate(
        &crate::kernel::NodeRuntimeStartInput {
            config_value,
            identity_receipt_ref: identity_receipt_ref.to_string(),
            index_receipt_refs: vec![dogfood_ref("adapter-index")?],
            source_gate_receipt_refs: vec![fixture_gate.gate_ref().to_string()],
            source_gate_receipt_values: vec![fixture_gate.value().clone()],
            profile_metadata_refs: vec![dogfood_ref("production-profile-metadata")?],
            capability_receipt_refs: capability_refs.to_vec(),
            resource_receipt_refs: resource_refs.to_vec(),
            version_refs: vec![dogfood_ref(env!("CARGO_PKG_VERSION"))?],
        },
        &fixture_gate,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) struct JobStackInput<'a> {
    pub(in super::super) state_root: &'a Path,
    pub(in super::super) source: &'a Path,
    pub(in super::super) target: &'a Path,
    pub(in super::super) policy_refs: &'a [String],
    pub(in super::super) capability_refs: &'a [String],
    pub(in super::super) resource_refs: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct JobRun {
    pub(in super::super) execution_request_ref: String,
    pub(in super::super) execution_receipt_ref: String,
    pub(in super::super) decision: String,
    pub(in super::super) diagnostics: Vec<String>,
    pub(in super::super) artifact_refs: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) struct GcWorkflowInput<'a> {
    pub(in super::super) root: &'a Path,
    pub(in super::super) bundle_dir: &'a Path,
    pub(in super::super) ledger_root: &'a Path,
    pub(in super::super) registry_root: &'a Path,
}

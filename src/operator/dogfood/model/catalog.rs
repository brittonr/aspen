use super::super::*;

mod records {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ReleaseExportVerifyReceipt {
        pub receipt_ref: String,
        pub decision: String,
        pub manifest_ref: String,
        pub promotion_summary_ref: String,
        pub diagnostics: Vec<String>,
        pub checks: Vec<(String, String)>,
        pub value: IoValue,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct LocalNodeDogfoodInput<'a> {
        pub state_root: &'a Path,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct LocalNodeDogfoodRun {
        pub decision: String,
        pub workflow_ref: String,
        pub workflow_value: IoValue,
        pub step_values: Vec<IoValue>,
        pub checkpoint_values: Vec<IoValue>,
        pub report_ref: String,
        pub report_value: IoValue,
        pub release_gate_ref: Option<String>,
        pub release_gate_value: Option<IoValue>,
        pub replay_verify_ref: Option<String>,
        pub replay_verify_value: Option<IoValue>,
        pub replay_index_ref: Option<String>,
        pub replay_index_value: Option<IoValue>,
        pub ledger_import_receipt_refs: Vec<String>,
    }
}
pub use self::records::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperatorStep {
    pub step_ref: String,
    pub name: String,
    pub request_ref: Option<String>,
    pub receipt_ref: Option<String>,
    pub decision: String,
    pub replay_status: String,
    pub mandatory: bool,
    pub artifact_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub checks: Vec<(String, String)>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperatorWorkflow {
    pub workflow_ref: String,
    pub workflow_id: String,
    pub steps: Vec<OperatorStep>,
    pub policy_refs: Vec<String>,
    pub capability_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub replay_profile: String,
    pub checks: Vec<(String, String)>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperatorCheckpoint {
    pub checkpoint_ref: String,
    pub workflow_id: String,
    pub sequence: u64,
    pub step_ref: String,
    pub request_ref: Option<String>,
    pub receipt_ref: Option<String>,
    pub result_ref: Option<String>,
    pub state_root_ref: String,
    pub checks: Vec<(String, String)>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DogfoodReport {
    pub report_ref: String,
    pub decision: String,
    pub workflow_ref: String,
    pub checkpoint_refs: Vec<String>,
    pub step_receipts: Vec<(String, String)>,
    pub gate_receipts: Vec<String>,
    pub repro_bundles: Vec<String>,
    pub final_state_ref: String,
    pub diagnostics: Vec<String>,
    pub checks: Vec<(String, String)>,
    pub value: IoValue,
}

pub fn operator_step_value(input: &OperatorStepInput<'_>) -> Result<IoValue> {
    validate_step_name(input.name)?;
    validate_decision(input.decision)?;
    validate_replay_status(input.replay_status)?;
    validate_optional_ref(input.request_ref, "operator step request ref")?;
    validate_optional_ref(input.receipt_ref, "operator step receipt ref")?;
    validate_refs(input.artifact_refs, "operator step artifact ref")?;
    ensure_count_at_most(input.artifact_refs.len(), CountCap(MAX_OPERATOR_REFS), "operator step artifact refs")?;
    ensure_count_at_most(input.diagnostics.len(), CountCap(MAX_OPERATOR_DIAGNOSTICS), "operator step diagnostics")?;
    let has_receipt = input.receipt_ref.is_some();
    let mandatory_status = if input.mandatory { "pass" } else { "diagnostic" };
    debug_assert!(!input.name.is_empty());
    debug_assert!(input.artifact_refs.len() <= MAX_OPERATOR_REFS);
    Ok(crate::codec::record("operator-step-v1", vec![
        crate::codec::string(crate::codec::OPERATOR_STEP_SCHEMA),
        crate::codec::record("name", vec![crate::codec::string(input.name)]),
        crate::codec::record("request", vec![optional_ref_value(input.request_ref)]),
        crate::codec::record("receipt", vec![optional_ref_value(input.receipt_ref)]),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("replay", vec![crate::codec::string(input.replay_status)]),
        crate::codec::record("mandatory", vec![crate::codec::bool_value(crate::codec::BooleanAtom::from(
            input.mandatory,
        ))]),
        crate::codec::record("artifacts", vec![refs_sequence(input.artifact_refs)]),
        crate::codec::record("diagnostics", vec![strings_sequence(input.diagnostics)]),
        checks_value_from_pairs(&[
            ("canonical-step", "pass"),
            ("explicit-request-ref", status(input.request_ref.is_some())),
            ("canonical-receipt-ref", status(has_receipt)),
            ("mandatory-classification", mandatory_status),
            ("no-text-oracle", "pass"),
        ]),
    ]))
}

pub fn parse_operator_step(value: &IoValue) -> Result<OperatorStep> {
    let fields = value
        .collect_simple_record("operator-step-v1", Some(10))
        .ok_or_else(|| Failure::invalid_harness("expected <operator-step-v1 ...>"))?;
    let ctx = Context("operator step");
    require_schema(&fields[0], crate::codec::OPERATOR_STEP_SCHEMA, ctx)?;
    let checks = parse_checks(&fields[9])?;
    require_check(&checks, "canonical-step", ctx)?;
    require_check(&checks, "no-text-oracle", ctx)?;
    let name = record_string(&fields[1], "name")?;
    let request_ref = record_optional_ref(&fields[2], "request")?;
    let receipt_ref = record_optional_ref(&fields[3], "receipt")?;
    let decision = record_string(&fields[4], "decision")?;
    let replay_status = record_string(&fields[5], "replay")?;
    let is_mandatory = record_bool(&fields[6], "mandatory")?;
    let artifact_refs = record_ref_sequence(&fields[7], "artifacts")?;
    let diagnostics = record_string_sequence(&fields[8], "diagnostics")?;
    validate_step_name(&name)?;
    validate_decision(&decision)?;
    validate_replay_status(&replay_status)?;
    let step_ref = crate::codec::canonical_hash(value)?;
    debug_assert!(!step_ref.is_empty());
    debug_assert!(!name.is_empty());
    Ok(OperatorStep {
        step_ref,
        name,
        request_ref,
        receipt_ref,
        decision,
        replay_status,
        mandatory: is_mandatory,
        artifact_refs,
        diagnostics,
        checks,
        value: value.clone(),
    })
}

pub fn operator_checkpoint_value(input: &OperatorCheckpointInput<'_>) -> Result<IoValue> {
    validate_workflow_id(input.workflow_id)?;
    validate_ref(input.step_ref, Context("operator checkpoint step ref"))?;
    validate_optional_ref(input.request_ref, "operator checkpoint request ref")?;
    validate_optional_ref(input.receipt_ref, "operator checkpoint receipt ref")?;
    validate_optional_ref(input.result_ref, "operator checkpoint result ref")?;
    validate_ref(input.state_root_ref, Context("operator checkpoint state root ref"))?;
    debug_assert!(input.workflow_id.starts_with("dogfood:"));
    debug_assert!(!input.step_ref.is_empty());
    Ok(crate::codec::record("operator-checkpoint-v1", vec![
        crate::codec::string(crate::codec::OPERATOR_CHECKPOINT_SCHEMA),
        crate::codec::record("workflow", vec![crate::codec::string(input.workflow_id)]),
        crate::codec::record("sequence", vec![crate::codec::u64_value(input.sequence)]),
        crate::codec::record("step", vec![crate::codec::string(input.step_ref)]),
        crate::codec::record("request", vec![optional_ref_value(input.request_ref)]),
        crate::codec::record("receipt", vec![optional_ref_value(input.receipt_ref)]),
        crate::codec::record("result", vec![optional_ref_value(input.result_ref)]),
        crate::codec::record("state-root", vec![crate::codec::string(input.state_root_ref)]),
        checks_value_from_pairs(&[
            ("checkpoint-after-step", "pass"),
            ("request-receipt-result-bound", status(input.receipt_ref.is_some() && input.result_ref.is_some())),
            ("explicit-state-root", "pass"),
        ]),
    ]))
}

pub fn parse_operator_checkpoint(value: &IoValue) -> Result<OperatorCheckpoint> {
    let fields = value
        .collect_simple_record("operator-checkpoint-v1", Some(9))
        .ok_or_else(|| Failure::invalid_harness("expected <operator-checkpoint-v1 ...>"))?;
    let ctx = Context("operator checkpoint");
    require_schema(&fields[0], crate::codec::OPERATOR_CHECKPOINT_SCHEMA, ctx)?;
    let checks = parse_checks(&fields[8])?;
    require_check(&checks, "checkpoint-after-step", ctx)?;
    require_check(&checks, "explicit-state-root", ctx)?;
    let workflow_id = record_string(&fields[1], "workflow")?;
    validate_workflow_id(&workflow_id)?;
    let sequence = record_u64(&fields[2], "sequence")?;
    let step_ref = record_ref(&fields[3], "step")?;
    let request_ref = record_optional_ref(&fields[4], "request")?;
    let receipt_ref = record_optional_ref(&fields[5], "receipt")?;
    let result_ref = record_optional_ref(&fields[6], "result")?;
    let state_root_ref = record_ref(&fields[7], "state-root")?;
    let checkpoint_ref = crate::codec::canonical_hash(value)?;
    debug_assert!(!checkpoint_ref.is_empty());
    debug_assert!(workflow_id.starts_with("dogfood:"));
    Ok(OperatorCheckpoint {
        checkpoint_ref,
        workflow_id,
        sequence,
        step_ref,
        request_ref,
        receipt_ref,
        result_ref,
        state_root_ref,
        checks,
        value: value.clone(),
    })
}

pub fn operator_workflow_value(input: &OperatorWorkflowInput<'_>) -> Result<IoValue> {
    validate_workflow_id(input.workflow_id)?;
    validate_refs(input.policy_refs, "operator workflow policy ref")?;
    validate_refs(input.capability_refs, "operator workflow capability ref")?;
    validate_refs(input.resource_refs, "operator workflow resource ref")?;
    ensure_count_at_most(input.steps.len(), CountCap(MAX_OPERATOR_STEPS), "operator workflow steps")?;
    let steps = input.steps.iter().map(parse_operator_step).collect::<Result<Vec<_>>>()?;
    let has_mandatory_step_authority = !input.capability_refs.is_empty() && !input.policy_refs.is_empty();
    let has_hidden_bypass = steps
        .iter()
        .any(|step| step.mandatory && (step.request_ref.is_none() || step.receipt_ref.is_none()));
    debug_assert_eq!(steps.len(), input.steps.len());
    debug_assert!(input.steps.len() <= MAX_OPERATOR_STEPS);
    Ok(crate::codec::record("operator-workflow-v1", vec![
        crate::codec::string(crate::codec::OPERATOR_WORKFLOW_SCHEMA),
        crate::codec::record("workflow-id", vec![crate::codec::string(input.workflow_id)]),
        crate::codec::record("steps", vec![crate::codec::sequence(input.steps.to_vec())]),
        crate::codec::record("policy", vec![refs_sequence(input.policy_refs)]),
        crate::codec::record("capability", vec![refs_sequence(input.capability_refs)]),
        crate::codec::record("resource", vec![refs_sequence(input.resource_refs)]),
        crate::codec::record("replay-profile", vec![crate::codec::string(input.replay_profile)]),
        checks_value_from_pairs(&[
            ("canonical-workflow", "pass"),
            ("no-hidden-bypass", status(!has_hidden_bypass)),
            ("explicit-operator-authority", status(has_mandatory_step_authority)),
            ("no-text-oracle", "pass"),
        ]),
    ]))
}

pub fn parse_operator_workflow(value: &IoValue) -> Result<OperatorWorkflow> {
    let fields = value
        .collect_simple_record("operator-workflow-v1", Some(8))
        .ok_or_else(|| Failure::invalid_harness("expected <operator-workflow-v1 ...>"))?;
    let ctx = Context("operator workflow");
    require_schema(&fields[0], crate::codec::OPERATOR_WORKFLOW_SCHEMA, ctx)?;
    let checks = parse_checks(&fields[7])?;
    require_check(&checks, "canonical-workflow", ctx)?;
    require_check(&checks, "no-hidden-bypass", ctx)?;
    require_check(&checks, "no-text-oracle", ctx)?;
    let step_values = record_iovalue_sequence(&fields[2], "steps")?;
    ensure_count_at_most(step_values.len(), CountCap(MAX_OPERATOR_STEPS), "operator workflow steps")?;
    let steps = step_values.iter().map(parse_operator_step).collect::<Result<Vec<_>>>()?;
    let workflow_ref = crate::codec::canonical_hash(value)?;
    debug_assert!(!workflow_ref.is_empty());
    debug_assert_eq!(steps.len(), step_values.len());
    Ok(OperatorWorkflow {
        workflow_ref,
        workflow_id: record_string(&fields[1], "workflow-id")?,
        steps,
        policy_refs: record_ref_sequence(&fields[3], "policy")?,
        capability_refs: record_ref_sequence(&fields[4], "capability")?,
        resource_refs: record_ref_sequence(&fields[5], "resource")?,
        replay_profile: record_string(&fields[6], "replay-profile")?,
        checks,
        value: value.clone(),
    })
}

pub(in super::super) struct ReportParts {
    pub(in super::super) checkpoint_refs: Vec<String>,
    pub(in super::super) step_receipts: Vec<(String, String)>,
    pub(in super::super) diagnostics: Vec<String>,
}

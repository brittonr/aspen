//! Target-side admission plans and loopback admission receipts: every readiness, authority,
//! evidence, and resource gate must pass before a job is admitted, and nothing executes.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobAdmissionPlan {
    pub plan_ref: String,
    pub request: super::super::JobAdmissionRequest,
    pub closure_refs: Vec<String>,
    pub stage_order: Vec<String>,
    pub stage_verdicts: Vec<super::super::AdmissionStageVerdict>,
    pub authority_receipt_refs: Vec<String>,
    pub source_gate_validation_refs: Vec<String>,
    pub resource_verdict: String,
    pub decision: String,
    /// The source gate is an unqualified fixture: the strict Octet source-gate check is recorded
    /// failed.
    pub is_unqualified_fixture_gate: bool,
    pub diagnostics: Vec<String>,
    pub value: super::super::IoValue,
    pub receipt_value: super::super::IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobAdmissionLoopback {
    pub receipt_ref: String,
    pub plan: JobAdmissionPlan,
    pub receipt_value: super::super::IoValue,
}

type Checks = Vec<(&'static str, &'static str)>;
type ReceiptInput<'a> = molten_job_dag_core::outcomes::AdmissionReceiptValueInput<'a, super::super::IoValue>;

struct PlanOutcomeInput {
    request: super::super::JobAdmissionRequest,
    readiness: super::super::gating::readiness::TargetScan,
    authority_receipt_refs: Vec<String>,
    source_gate_validation_refs: Vec<String>,
    has_explicit_authority: bool,
    has_capability_authority: bool,
    has_sync_evidence: bool,
    has_source_gate_evidence: bool,
    is_unqualified_fixture_gate: bool,
    has_resource_profile: bool,
    diagnostics: Vec<String>,
}

pub fn admission_plan_value(
    target_registry: &super::super::FilePath,
    request_value: &super::super::IoValue,
) -> super::super::Result<JobAdmissionPlan> {
    admission_plan_with_gate(target_registry, request_value, None)
}

fn admission_plan_with_gate(
    target_registry: &super::super::FilePath,
    request_value: &super::super::IoValue,
    fixture: Option<&crate::quality::UnqualifiedFixtureGate>,
) -> super::super::Result<JobAdmissionPlan> {
    let request = super::super::parse_job_admission_request_value(request_value)?;
    let mut diagnostics = Vec::new();
    let has_explicit_authority =
        super::super::gating::vetting::explicit_admission_authority(&request, &mut diagnostics);
    let (has_capability_authority, authority_receipt_refs) =
        super::super::gating::vetting::capability_contexts_admit(target_registry, &request, &mut diagnostics)?;
    let has_sync_evidence = super::super::gating::vetting::sync_evidence_bound(&request, &mut diagnostics);
    let (has_source_gate_evidence, source_gate_validation_refs) = match fixture {
        None => super::super::gating::vetting::source_gate_evidence_bound(target_registry, &request, &mut diagnostics)?,
        Some(fixture) => {
            super::super::gating::vetting::fixture_gate_evidence_bound(&request, fixture, &mut diagnostics)
        }
    };
    let readiness = super::super::gating::readiness::scan_target(target_registry, &request, &mut diagnostics)?;
    let has_resource_profile =
        super::super::gating::vetting::resource_profile_admits(&request, &readiness.stage_order, &mut diagnostics)?;
    debug_assert!(!request.job_ref.is_empty());
    debug_assert!(has_capability_authority || !request.capability_refs.is_empty() || !diagnostics.is_empty());
    finish_plan(PlanOutcomeInput {
        request,
        readiness,
        authority_receipt_refs,
        source_gate_validation_refs,
        has_explicit_authority,
        has_capability_authority,
        has_sync_evidence,
        has_source_gate_evidence,
        is_unqualified_fixture_gate: fixture.is_some(),
        has_resource_profile,
        diagnostics,
    })
}

/// The canonical admission receipt as a shell value.
fn admission_receipt_value(input: ReceiptInput<'_>) -> super::super::Result<super::super::IoValue> {
    let receipt =
        molten_job_dag_core::outcomes::admission_receipt_value(input).map_err(super::super::bridge::convert::denied)?;
    super::super::bridge::convert::shell(receipt)
}

fn finish_plan(input: PlanOutcomeInput) -> super::super::Result<JobAdmissionPlan> {
    let decision = plan_decision(&input);
    let resource_verdict = if input.has_resource_profile { "pass" } else { "deny" }.to_string();
    let checks = plan_checks(&input);
    let value = super::super::bridge::convert::shell(molten_job_dag_core::outcomes::admission_plan_value(
        molten_job_dag_core::outcomes::AdmissionPlanRecordInput {
            request: &input.request,
            closure_refs: &input.readiness.closure_refs,
            stage_order: &input.readiness.stage_order,
            stage_verdicts: &input.readiness.stage_verdicts,
            authority_receipt_refs: &input.authority_receipt_refs,
            resource_verdict: &resource_verdict,
            decision,
            diagnostics: &input.diagnostics,
            checks: &checks,
        },
    ))?;
    let plan_ref = crate::codec::canonical_hash(&value)?;
    debug_assert!(!plan_ref.is_empty());
    debug_assert!(matches!(decision, "pass" | "deny"));
    let receipt_value = admission_receipt_value(ReceiptInput {
        operation: "admit-plan",
        decision,
        request: &input.request,
        plan_ref: &plan_ref,
        closure_refs: &input.readiness.closure_refs,
        stage_order: &input.readiness.stage_order,
        authority_receipt_refs: &input.authority_receipt_refs,
        source_gate_validation_refs: &input.source_gate_validation_refs,
        resource_verdict: &resource_verdict,
        diagnostics: &input.diagnostics,
        checks: &checks,
    })?;
    Ok(JobAdmissionPlan {
        plan_ref,
        request: input.request,
        closure_refs: input.readiness.closure_refs,
        stage_order: input.readiness.stage_order,
        stage_verdicts: input.readiness.stage_verdicts,
        authority_receipt_refs: input.authority_receipt_refs,
        source_gate_validation_refs: input.source_gate_validation_refs,
        resource_verdict,
        decision: decision.to_string(),
        is_unqualified_fixture_gate: input.is_unqualified_fixture_gate,
        diagnostics: input.diagnostics,
        value,
        receipt_value,
    })
}

/// `pass` only when every readiness, authority, evidence, and resource gate passed.
fn plan_decision(input: &PlanOutcomeInput) -> &'static str {
    let gates = [
        input.readiness.has_target_closure,
        input.readiness.has_valid_topology,
        input.readiness.has_executable_artifacts,
        input.has_explicit_authority,
        input.has_capability_authority,
        input.has_sync_evidence,
        input.has_source_gate_evidence,
        input.has_resource_profile,
    ];
    if gates.into_iter().all(std::convert::identity) {
        "pass"
    } else {
        "deny"
    }
}

fn plan_checks(input: &PlanOutcomeInput) -> Checks {
    let has_strict_source_gate = input.has_source_gate_evidence && !input.is_unqualified_fixture_gate;
    let mut checks = vec![
        ("target-closure-present", super::super::bridge::fields::status(input.readiness.has_target_closure)),
        ("trellis-topology", super::super::bridge::fields::status(input.readiness.has_valid_topology)),
        (
            "executable-artifact-gate",
            super::super::bridge::fields::status(input.readiness.has_executable_artifacts),
        ),
        ("explicit-authority", super::super::bridge::fields::status(input.has_explicit_authority)),
        ("capability-authority-context", super::super::bridge::fields::status(input.has_capability_authority)),
        ("resource-profile", super::super::bridge::fields::status(input.has_resource_profile)),
        ("sync-evidence-bound", super::super::bridge::fields::status(input.has_sync_evidence)),
        ("strict-octet-source-gate-bound", super::super::bridge::fields::status(has_strict_source_gate)),
        ("no-execution", "pass"),
    ];
    if input.is_unqualified_fixture_gate {
        checks.push((
            "unqualified-fixture-source-gate",
            super::super::bridge::fields::status(input.has_source_gate_evidence),
        ));
    }
    debug_assert!(checks.len() >= 9);
    debug_assert_eq!(checks.len(), if input.is_unqualified_fixture_gate { 10 } else { 9 });
    checks
}

pub fn admission_loopback(
    target_registry: &super::super::FilePath,
    request_value: &super::super::IoValue,
) -> super::super::Result<JobAdmissionLoopback> {
    loopback_receipt_for(admission_plan_value(target_registry, request_value)?)
}

/// Local dogfood admission over an unqualified fixture gate instead of strict Octet evidence. The
/// plan and receipt record the strict source-gate check as failed and carry the fixture marker.
// r[impl molten.operator_dogfood_node_workflow.spec.unqualified_fixture_gate]
pub(crate) fn admission_loopback_with_unqualified_fixture_gate(
    target_registry: &super::super::FilePath,
    request_value: &super::super::IoValue,
    fixture: &crate::quality::UnqualifiedFixtureGate,
) -> super::super::Result<JobAdmissionLoopback> {
    loopback_receipt_for(admission_plan_with_gate(target_registry, request_value, Some(fixture))?)
}

/// The checks a loopback admission receipt records for `plan`.
fn loopback_checks(plan: &JobAdmissionPlan) -> Checks {
    let is_pass = plan.decision == "pass";
    let has_passing_verdicts = plan.stage_verdicts.iter().all(|verdict| verdict.decision == "pass");
    let request = &plan.request;
    let has_explicit_authority = !request.policy_refs.is_empty() && !request.capability_refs.is_empty();
    let has_sync_evidence = request.evidence_refs.iter().any(|reference| reference == &request.sync_ref);
    let has_gate_evidence = request.evidence_refs.iter().any(|reference| reference != &request.sync_ref);
    let has_strict_source_gate = !plan.is_unqualified_fixture_gate && has_gate_evidence;
    let mut checks = vec![
        (
            "target-closure-present",
            super::super::bridge::fields::status(is_pass || !plan.closure_refs.is_empty()),
        ),
        ("trellis-topology", super::super::bridge::fields::status(has_passing_verdicts)),
        ("executable-artifact-gate", super::super::bridge::fields::status(has_passing_verdicts)),
        ("explicit-authority", super::super::bridge::fields::status(has_explicit_authority)),
        (
            "capability-authority-context",
            super::super::bridge::fields::status(!plan.authority_receipt_refs.is_empty() && is_pass),
        ),
        ("resource-profile", super::super::bridge::fields::status(plan.resource_verdict == "pass")),
        ("sync-evidence-bound", super::super::bridge::fields::status(has_sync_evidence)),
        ("strict-octet-source-gate-bound", super::super::bridge::fields::status(has_strict_source_gate)),
        ("loopback-admission", "pass"),
        ("no-execution", "pass"),
    ];
    if plan.is_unqualified_fixture_gate {
        checks.push(("unqualified-fixture-source-gate", super::super::bridge::fields::status(is_pass)));
    }
    debug_assert!(checks.len() >= 10);
    debug_assert_eq!(checks.len(), if plan.is_unqualified_fixture_gate { 11 } else { 10 });
    checks
}

fn loopback_receipt_for(plan: JobAdmissionPlan) -> super::super::Result<JobAdmissionLoopback> {
    let checks = loopback_checks(&plan);
    let receipt_value = admission_receipt_value(ReceiptInput {
        operation: "admit-loopback",
        decision: &plan.decision,
        request: &plan.request,
        plan_ref: &plan.plan_ref,
        closure_refs: &plan.closure_refs,
        stage_order: &plan.stage_order,
        authority_receipt_refs: &plan.authority_receipt_refs,
        source_gate_validation_refs: &plan.source_gate_validation_refs,
        resource_verdict: &plan.resource_verdict,
        diagnostics: &plan.diagnostics,
        checks: &checks,
    })?;
    let receipt_ref = crate::codec::canonical_hash(&receipt_value)?;
    debug_assert!(!receipt_ref.is_empty());
    debug_assert!(!checks.is_empty());
    Ok(JobAdmissionLoopback {
        receipt_ref,
        plan,
        receipt_value,
    })
}

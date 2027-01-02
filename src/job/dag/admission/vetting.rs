//! The authority, evidence, and resource gates of a target-side admission request: explicit refs,
//! authority contexts admitting `job:execute`, sync and strict Octet source-gate evidence (or an
//! unqualified fixture gate), and a resource profile covering every selected stage.

const EXECUTE_CAPABILITY: &str = "job:execute";
/// Job admission has no clock; capability scope is admitted at logical time zero.
const ADMISSION_LOGICAL_TIME: u64 = 0;
/// Each selected stage needs one resource slot.
const STAGE_SLOT_COST: u64 = 1;

/// Whether the request names policy, capability, evidence, and resource refs; each missing kind
/// adds its diagnostic.
pub(in super::super) fn explicit_admission_authority(
    request: &super::super::JobAdmissionRequest,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> bool {
    let required = [
        (&request.policy_refs, "job admission missing explicit policy refs"),
        (&request.capability_refs, "job admission missing explicit capability refs"),
        (&request.evidence_refs, "job admission missing explicit evidence refs"),
        (&request.resource_refs, "job admission missing explicit resource refs"),
    ];
    let mut has_explicit_authority = true;
    for (refs, diagnostic) in required {
        if refs.is_empty() {
            has_explicit_authority = false;
            push_static_diagnostic(diagnostics, diagnostic);
        }
    }
    has_explicit_authority
}

fn push_static_diagnostic(diagnostics: &mut impl crate::bounded::VecSink<String>, diagnostic: &str) {
    diagnostics.push_item(diagnostic.to_string());
}

/// Admit `job:execute` over the request's job with the authority context `capability_ref` names;
/// records the admission receipt and returns whether it passed.
fn admit_capability(
    target_registry: &super::super::FilePath,
    request: &super::super::JobAdmissionRequest,
    capability_ref: &str,
    receipt_refs: &mut impl crate::bounded::VecSink<String>,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> super::super::Result<bool> {
    let Some(context_value) = authority_context_value_for_ref(target_registry, capability_ref)? else {
        diagnostics.push_item(format!(
            "capability ref {capability_ref} is not an authority-context artifact in target registry"
        ));
        return Ok(false);
    };
    // Job admission has no independent principal or key source; it admits capability scope
    // only, and the receipt records that non-claim.
    let admission = crate::delegation::admit_capability_scope(crate::delegation::GrantScopeAdmissionInput {
        context_value: &context_value,
        requested_capability: EXECUTE_CAPABILITY,
        requested_scope: &request.job_ref,
        logical_time: ADMISSION_LOGICAL_TIME,
        revocation_values: &[],
    })?;
    super::super::bridge::fields::push_bounded(
        receipt_refs,
        admission.receipt.receipt_ref.clone(),
        super::super::bridge::fields::MAX_JOB_REFS,
        "job admission authority receipt refs",
    )?;
    let is_pass = admission.decision == "pass";
    if !is_pass {
        diagnostics.push_item(format!("authority context {capability_ref} denied job:execute for {}", request.job_ref));
    }
    debug_assert!(!admission.receipt.receipt_ref.is_empty());
    debug_assert!(!capability_ref.is_empty());
    Ok(is_pass)
}

/// Whether any capability ref names an authority context admitting `job:execute`, and every
/// authority admission receipt in request order.
pub(in super::super) fn capability_contexts_admit(
    target_registry: &super::super::FilePath,
    request: &super::super::JobAdmissionRequest,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> super::super::Result<(bool, Vec<String>)> {
    if request.capability_refs.is_empty() {
        return Ok((false, Vec::new()));
    }
    let mut has_passing_authority = false;
    let mut receipt_refs = Vec::new();
    for capability_ref in &request.capability_refs {
        has_passing_authority |=
            admit_capability(target_registry, request, capability_ref, &mut receipt_refs, diagnostics)?;
    }
    if !has_passing_authority {
        diagnostics.push_item(format!("no authority context admits job:execute for {}", request.job_ref));
    }
    Ok((has_passing_authority, receipt_refs))
}

fn authority_context_value_for_ref(
    target_registry: &super::super::FilePath,
    context_ref: &str,
) -> super::super::Result<Option<super::super::IoValue>> {
    super::super::bridge::fields::validate_ref(
        context_ref,
        crate::codec::FieldLabel("job admission authority context ref"),
    )?;
    for artifact in crate::objects::list_entries(target_registry, None)? {
        let payload = crate::objects::read_payload(target_registry, &artifact.artifact_ref)?;
        if let Ok(context) = crate::delegation::parse_context(&payload)
            && context.context_ref == context_ref
        {
            return Ok(Some(payload));
        }
    }
    Ok(None)
}

/// Whether the request's evidence refs bind its sync evidence.
pub(in super::super) fn sync_evidence_bound(
    request: &super::super::JobAdmissionRequest,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> bool {
    let is_bound = request.evidence_refs.iter().any(|reference| reference == &request.sync_ref);
    if !is_bound {
        diagnostics.push_item(format!("job admission evidence refs do not bind sync evidence {}", request.sync_ref));
    }
    is_bound
}

/// Whether the request's evidence refs bind the unqualified fixture gate, with its validation ref.
pub(in super::super) fn fixture_gate_evidence_bound(
    request: &super::super::JobAdmissionRequest,
    fixture: &crate::quality::UnqualifiedFixtureGate,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> (bool, Vec<String>) {
    if request.evidence_refs.iter().any(|reference| reference == fixture.gate_ref()) {
        return (true, vec![fixture.validation_ref().to_string()]);
    }
    diagnostics.push_item(format!("job admission evidence refs do not bind fixture gate {}", fixture.gate_ref()));
    (false, Vec::new())
}

/// Validate one candidate strict Octet source gate for the request's job; records the validation
/// and returns whether it passed.
fn validate_gate_candidate(
    target_registry: &super::super::FilePath,
    request: &super::super::JobAdmissionRequest,
    candidate: &str,
    validation_refs: &mut impl crate::bounded::VecSink<String>,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> super::super::Result<bool> {
    let Some(value) = source_gate_value_for_ref(target_registry, candidate)? else {
        diagnostics.push_item(format!(
            "strict Octet source gate evidence {candidate} is not available as a target artifact payload"
        ));
        return Ok(false);
    };
    let validation = crate::quality::verify_tree_lint_check(&crate::quality::SourceCheckValidationInput {
        consumer: "job-remote-admission".to_string(),
        subject_ref: request.job_ref.clone(),
        receipt_value: Some(value),
        source_scope: Vec::new(),
    })?;
    super::super::bridge::fields::push_bounded(
        validation_refs,
        validation.validation_ref.clone(),
        super::super::bridge::fields::MAX_JOB_REFS,
        "job admission source gate validation refs",
    )?;
    let is_pass = validation.decision == "pass";
    if !is_pass {
        diagnostics
            .push_item(format!("strict Octet source gate {candidate} denied validation {}", validation.validation_ref));
    }
    debug_assert!(!validation.validation_ref.is_empty());
    debug_assert!(!candidate.is_empty());
    Ok(is_pass)
}

/// Whether any evidence ref other than the sync ref is a passing strict Octet source gate, and
/// every validation ref in request order.
pub(in super::super) fn source_gate_evidence_bound(
    target_registry: &super::super::FilePath,
    request: &super::super::JobAdmissionRequest,
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> super::super::Result<(bool, Vec<String>)> {
    let candidates =
        request.evidence_refs.iter().filter(|reference| *reference != &request.sync_ref).collect::<Vec<_>>();
    if candidates.is_empty() {
        diagnostics.push_item("job admission missing strict Octet source gate evidence ref".to_string());
        return Ok((false, Vec::new()));
    }
    let mut validation_refs = Vec::new();
    let mut has_passing_source_gate = false;
    for candidate in candidates {
        has_passing_source_gate |=
            validate_gate_candidate(target_registry, request, candidate, &mut validation_refs, diagnostics)?;
    }
    if !has_passing_source_gate {
        diagnostics.push_item("job admission found no passing strict Octet source gate validation".to_string());
    }
    Ok((has_passing_source_gate, validation_refs))
}

/// The payload stored under `gate_ref`, or the target payload whose canonical hash is `gate_ref`.
fn source_gate_value_for_ref(
    target_registry: &super::super::FilePath,
    gate_ref: &str,
) -> super::super::Result<Option<super::super::IoValue>> {
    super::super::bridge::fields::validate_ref(gate_ref, crate::codec::FieldLabel("job admission source gate ref"))?;
    if let Ok(value) = crate::objects::read_payload(target_registry, gate_ref) {
        return Ok(Some(value));
    }
    for artifact in crate::objects::list_entries(target_registry, None)? {
        let payload = crate::objects::read_payload(target_registry, &artifact.artifact_ref)?;
        if crate::codec::canonical_hash(&payload)? == gate_ref {
            return Ok(Some(payload));
        }
    }
    Ok(None)
}

/// Whether the request's resource refs admit every stage of `stage_order`, one slot per stage.
pub(in super::super) fn resource_profile_admits(
    request: &super::super::JobAdmissionRequest,
    stage_order: &[String],
    diagnostics: &mut impl crate::bounded::VecSink<String>,
) -> super::super::Result<bool> {
    if request.resource_refs.is_empty() {
        return Ok(false);
    }
    let stages = stage_order.iter().map(|stage| (stage.as_str(), STAGE_SLOT_COST)).collect::<Vec<_>>();
    let available_slots = super::super::bridge::fields::usize_to_u64(request.resource_refs.len(), "job resource refs")?;
    let planned = crate::supplies::plan_job_stages(&stages, available_slots)?;
    if planned.len() == stage_order.len() {
        return Ok(true);
    }
    diagnostics.push_item(format!(
        "job admission resource refs admit {} of {} selected stages",
        planned.len(),
        stage_order.len()
    ));
    Ok(false)
}

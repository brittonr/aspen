use super::*;

pub(super) struct CandidateCheck<'a> {
    pub(super) label: &'static str,
    pub(super) expected_source_ref: &'a str,
    pub(super) decision: &'a str,
}

pub(super) fn validate_candidate_evidence(
    check: CandidateCheck<'_>,
    bindings: &[CandidateEvidenceBinding<'_>],
) -> Result<()> {
    let label = check.label;
    if bindings.len() > MAX_PROD_REFS {
        return Err(Failure::invalid_harness(format!(
            "production readiness {label} binding count {} exceeds bound {MAX_PROD_REFS}",
            bindings.len()
        )));
    }
    if is_pass(check.decision) && bindings.is_empty() {
        return Err(Failure::invalid_harness(format!(
            "passing production readiness receipt requires at least one {label} candidate evidence binding"
        )));
    }
    for binding in bindings {
        validate_content_ref(binding.artifact_ref).map_err(|error| {
            Failure::invalid_harness(format!(
                "invalid production readiness {label} artifact ref {}: {error}",
                binding.artifact_ref
            ))
        })?;
        validate_content_ref(binding.source_ref).map_err(|error| {
            Failure::invalid_harness(format!(
                "invalid production readiness {label} candidate source ref {}: {error}",
                binding.source_ref
            ))
        })?;
        if binding.source_ref != check.expected_source_ref {
            return Err(Failure::invalid_harness(format!(
                "production readiness {label} candidate source mismatch: expected {}, observed {}",
                check.expected_source_ref, binding.source_ref
            )));
        }
    }
    debug_assert!(bindings.len() <= MAX_PROD_REFS);
    debug_assert!(!is_pass(check.decision) || !bindings.is_empty());
    Ok(())
}

pub(super) fn candidate_evidence_field(label: &'static str, bindings: &[CandidateEvidenceBinding<'_>]) -> IoValue {
    let values = bindings
        .iter()
        .map(|binding| record("candidate-evidence", vec![string(binding.artifact_ref), string(binding.source_ref)]))
        .collect();
    record(label, vec![sequence(values)])
}

pub fn release_candidate_gate_value(input: &ReleaseCandidateGateInput<'_>) -> Result<IoValue> {
    let gate = ReleaseGate::new(input);
    gate.validate()?;
    gate.value()
}

pub(super) fn decision_field(decision: &str) -> IoValue {
    record("decision", vec![string(decision)])
}

pub(super) fn diagnostics_field(values: &[String]) -> Result<IoValue> {
    Ok(record("diagnostics", vec![sequence(string_values("diagnostic", values)?)]))
}

pub(super) fn refs_field(label: &'static str, refs: &[String]) -> Result<IoValue> {
    Ok(record(label, vec![sequence(ref_values(label, refs)?)]))
}

pub(super) fn texts_field(label: &'static str, values: &[String]) -> Result<IoValue> {
    Ok(record(label, vec![sequence(string_values(label, values)?)]))
}

pub(super) fn checks_field(checks: Vec<IoValue>) -> IoValue {
    record("checks", vec![sequence(checks)])
}

#[derive(Clone, Copy)]
pub(super) struct CheckStatus(&'static str);

impl CheckStatus {
    pub(super) const PASS: Self = Self("pass");
    pub(super) const DENY: Self = Self("deny");
}

pub(super) fn check_value(name: &'static str, status: CheckStatus) -> IoValue {
    record("check", vec![string(name), string(status.0)])
}

pub(super) const fn pass_check(is_failed: bool) -> CheckStatus {
    if is_failed {
        CheckStatus::DENY
    } else {
        CheckStatus::PASS
    }
}

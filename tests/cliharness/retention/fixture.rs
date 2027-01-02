use super::check::*;
use crate::suite::support::*;

pub(super) fn store_retention_cli_admission(input: RetentionAdmissionInput<'_>) -> CliResult<String> {
    Ok(
        molten::custody::store_evidence_admission(&input.candidate.root, &molten::custody::EvidenceAdmissionInput {
            kind: input.kind,
            decision: "pass",
            requester_ref: &input.candidate.requester_ref,
            object_ref: &input.candidate.object_ref,
            object_kind: &input.candidate.object_kind,
            retention_class: &input.candidate.retention_class,
            action: &input.candidate.action,
            bound_refs: &[test_ref(&format!("{}-{}", input.candidate.object_ref, input.label))?],
            retained_refs: &[],
            remote_refs: &[],
            is_reference_index_complete: true,
            is_current: true,
            revoked_refs: &[],
            diagnostics: &[],
        })?
        .admission_ref,
    )
}

pub(super) fn run_gc_plan_cli(
    candidate: &RetentionCliCandidate,
    subsystem: &str,
    out: &std::path::Path,
) -> CliResult<molten::custody::GcPlan> {
    let mut command = molten_cmd();
    command
        .args(["test", "retention", "gc-plan", "--root"])
        .arg(&candidate.root)
        .args(["--subsystem", subsystem, "--object-ref"])
        .arg(&candidate.object_ref)
        .args(["--object-kind"])
        .arg(&candidate.object_kind)
        .args(["--retention-class"])
        .arg(&candidate.retention_class)
        .args(["--action"])
        .arg(&candidate.action)
        .args(["--out"])
        .arg(out);
    add_retention_args(&mut command, candidate);
    let output = command.output()?;
    assert_success(&output, "retention gc-plan regression fixture");
    let plan = molten::custody::parse_gc_plan(&read_preserves(out)?)?;
    assert_eq!(plan.decision, "pass");
    debug_assert!(out.is_file());
    Ok(plan)
}

pub(super) fn add_retention_args(command: &mut std::process::Command, candidate: &RetentionCliCandidate) {
    command
        .args(["--retention-requester"])
        .arg(&candidate.requester_ref)
        .args(["--retention-policy-ref"])
        .arg(&candidate.policy_ref)
        .args(["--retention-authority-ref"])
        .arg(&candidate.authority_ref)
        .args(["--retention-evidence-ref"])
        .arg(&candidate.support_ref)
        .args(["--retention-reference-index-ref"])
        .arg(&candidate.index_ref)
        .args(["--retention-reference-index-complete"]);
}

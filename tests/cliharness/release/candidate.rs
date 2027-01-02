use crate::suite::support::*;

pub(super) fn release_profile_ref(label: &str) -> String {
    molten::codec::content_ref_from_bytes(label.as_bytes())
}

pub(super) fn release_profile_command(out: &std::path::Path, include_candidate: bool) -> std::process::Command {
    let generated_ref = release_profile_ref("generated-profile");
    let policy_hash = release_profile_ref("valence-policy").replace("blake3:", "");
    let mut command = molten_cmd();
    command
        .args(["test", "gate", "release-profile"])
        .args(["--profile-id", "candidate-bound-release-profile"])
        .args(["--tier", "release"])
        .args(["--source-gate-ref", &release_profile_ref("source-gate")])
        .args(["--policy-ref", &release_profile_ref("policy")])
        .args(["--octet-ref", &release_profile_ref("octet")])
        .args(["--cairn-ref", &release_profile_ref("cairn")])
        .args(["--stack-provenance-ref", &release_profile_ref("stack-provenance")])
        .args(["--production-profile-ref", &release_profile_ref("production-profile")])
        .args(["--expected-generated-export-ref", &generated_ref])
        .args(["--actual-generated-export-ref", &generated_ref])
        .arg("--stack-provenance-required")
        .args(["--accepted-valence-policy-hash", &policy_hash])
        .args(["--caveat", "release-profile-command-fixture-only"])
        .arg("--out")
        .arg(out);
    if include_candidate {
        command.args(["--candidate-ref", &release_profile_ref("candidate")]);
    }
    debug_assert!(!generated_ref.is_empty());
    debug_assert!(!policy_hash.is_empty());
    command
}

// r[verify molten.prod_release_profile.executable_gate]
// r[verify molten.prod_ops.release_profile.candidate_binding]
#[test]
fn release_profile_cli_emits_candidate_bound_pass_value() -> CliResult<()> {
    let dir = temp_dir("release-profile-cli-pass")?;
    let out = dir.join("release-profile-pass.preserves");
    let output = release_profile_command(&out, true).output()?;

    assert_success(&output, "release profile gate pass");
    let text = std::fs::read_to_string(out)?;
    assert!(text.contains("release-profile-validation-v1"));
    assert!(text.contains("candidate-ref"));
    assert!(text.contains("pass"));
    Ok(())
}

// r[verify molten.prod_release_profile.executable_gate]
// r[verify molten.prod_ops.release_profile.candidate_binding]
#[test]
fn release_profile_cli_preserves_deny_value_for_missing_candidate() -> CliResult<()> {
    let dir = temp_dir("release-profile-cli-deny")?;
    let out = dir.join("release-profile-deny.preserves");
    let output = release_profile_command(&out, false).output()?;

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("missing-release-candidate-ref"));
    let text = std::fs::read_to_string(out)?;
    assert!(text.contains("release-profile-validation-v1"));
    assert!(text.contains("missing-release-candidate-ref"));
    assert!(text.contains("deny"));
    Ok(())
}

pub(super) fn release_candidate_gate_ref(label: &str) -> String {
    molten::codec::content_ref_from_bytes(label.as_bytes())
}

pub(super) fn release_candidate_gate_command(out: &std::path::Path, rust_source_ref: &str) -> std::process::Command {
    let source_ref = release_candidate_gate_ref("reviewed-candidate-source");
    let artifact_ref = release_candidate_gate_ref("candidate-evidence-artifact");
    let binding = format!("{artifact_ref}@{source_ref}");
    let rust_binding = format!("{artifact_ref}@{rust_source_ref}");
    let mut command = molten_cmd();
    command
        .args(["test", "prod-soak", "release-candidate-gate"])
        .args(["--candidate", "molten-limited-internal-pilot"])
        .args(["--source-ref", &source_ref])
        .args(["--rust-validation-binding", &rust_binding])
        .args(["--nextest-binding", &binding])
        .args(["--nix-check-binding", &binding])
        .args(["--cairn-validation-binding", &binding])
        .args(["--octet-binding", &binding])
        .args(["--dogfood-binding", &binding])
        .args(["--bundle-verify-binding", &binding])
        .args(["--promotion-binding", &binding])
        .args(["--export-verify-binding", &binding])
        .args(["--pilot-decision-binding", &binding])
        .arg("--out")
        .arg(out);
    debug_assert!(!source_ref.is_empty());
    debug_assert!(!rust_binding.is_empty());
    command
}

// r[verify molten.prod_release_candidate.evidence_source_binding]
#[test]
fn release_candidate_cli_records_one_candidate_for_all_evidence() -> CliResult<()> {
    let dir = temp_dir("release-candidate-binding-pass")?;
    let out = dir.join("candidate.preserves");
    let source_ref = release_candidate_gate_ref("reviewed-candidate-source");
    let output = release_candidate_gate_command(&out, &source_ref).output()?;

    assert_success(&output, "candidate-bound release gate");
    let text = std::fs::read_to_string(out)?;
    assert!(text.contains("prod-release-candidate-gate-v2"));
    assert!(text.contains("candidate-evidence"));
    assert!(text.contains(&source_ref));
    assert!(text.contains("all-evidence-candidate-bound"));
    Ok(())
}

// r[verify molten.prod_release_candidate.evidence_source_binding]
#[test]
fn release_candidate_cli_denies_mismatched_or_malformed_binding() -> CliResult<()> {
    let dir = temp_dir("release-candidate-binding-deny")?;
    let mismatch_out = dir.join("mismatch.preserves");
    let other_source_ref = release_candidate_gate_ref("other-candidate-source");
    let mismatch = release_candidate_gate_command(&mismatch_out, &other_source_ref).output()?;

    assert!(!mismatch.status.success());
    assert!(String::from_utf8_lossy(&mismatch.stderr).contains("Rust validation candidate source mismatch"));

    let malformed_out = dir.join("malformed.preserves");
    let source_ref = release_candidate_gate_ref("reviewed-candidate-source");
    let mut malformed = release_candidate_gate_command(&malformed_out, &source_ref);
    malformed.args(["--rust-validation-binding", "missing-source-member"]);
    let malformed = malformed.output()?;
    assert!(!malformed.status.success());
    assert!(String::from_utf8_lossy(&malformed.stderr).contains("must use ARTIFACT_REF@SOURCE_REF"));
    Ok(())
}

use crate::tests::*;

#[test]
fn provenance_commands_work() {
    let dir = temp_dir("provenance-cli");
    let artifact_ref = synthetic_ref("provenance-artifact").expect("artifact ref");
    reviewed_provenance_passes(&dir, &artifact_ref);
    sandbox_provenance_denies(&dir);
    let build = write_and_verify_build_record(&dir, &artifact_ref);
    reproducible_provenance_passes(&dir, &artifact_ref, &build);
    build_mismatch_denies(build);
}

struct ProvenanceBuildFixture {
    build_record: PathBuf,
    build_pass: PathBuf,
    actual_ref: String,
}

fn reviewed_provenance_passes(dir: &Path, artifact_ref: &str) {
    let fixture_out = dir.join("reviewed.preserves");
    run_provenance_command(ProvenanceCommand::Fixture {
        artifact_ref: artifact_ref.to_string(),
        out: Some(fixture_out.clone()),
    })
    .expect("write reviewed provenance fixture");
    run_provenance_command(ProvenanceCommand::Show {
        artifact: fixture_out.clone(),
    })
    .expect("show provenance fixture");
    assert!(fixture_out.exists());
    let pass_receipt = dir.join("provenance-pass.preserves");
    evaluate_provenance_record(EvalRecordInput {
        operation: "install",
        artifact_ref,
        provenance_path: fixture_out,
        receipt_out: pass_receipt.clone(),
    });
    assert!(pass_receipt.exists());
    assert_provenance_summary(&pass_receipt, "decision=pass");
}

fn sandbox_provenance_denies(dir: &Path) {
    let sandbox_ref = synthetic_ref("provenance-sandbox-artifact").expect("sandbox ref");
    let sandbox_out = dir.join("sandbox.preserves");
    run_provenance_command(ProvenanceCommand::Record {
        artifact_ref: sandbox_ref.clone(),
        trust_state: molten::lineage_meta::TRUST_STATE_SANDBOX_ONLY.to_string(),
        source_refs: vec![synthetic_ref("provenance-source").expect("source ref")],
        dependency_closure_ref: synthetic_ref("provenance-deps").expect("deps ref"),
        toolchain_refs: vec![synthetic_ref("provenance-toolchain").expect("toolchain ref")],
        builder_ref: synthetic_ref("provenance-builder").expect("builder ref"),
        review_refs: Vec::new(),
        test_refs: Vec::new(),
        source_gate_refs: Vec::new(),
        policy_refs: vec![synthetic_ref("provenance-policy").expect("policy ref")],
        build_record_refs: Vec::new(),
        out: Some(sandbox_out.clone()),
    })
    .expect("write sandbox provenance record");
    assert!(sandbox_out.exists());
    let deny_receipt = dir.join("provenance-deny.preserves");
    evaluate_provenance_record(EvalRecordInput {
        operation: "run",
        artifact_ref: &sandbox_ref,
        provenance_path: sandbox_out,
        receipt_out: deny_receipt.clone(),
    });
    assert!(deny_receipt.exists());
    assert_provenance_summary(&deny_receipt, "decision=deny");
}

fn write_and_verify_build_record(dir: &Path, artifact_ref: &str) -> ProvenanceBuildFixture {
    let build_record = dir.join("build-record.preserves");
    run_provenance_command(ProvenanceCommand::BuildRecord {
        expected_artifact_ref: artifact_ref.to_string(),
        source_refs: vec![synthetic_ref("provenance-build-source").expect("build source ref")],
        dependency_closure_ref: synthetic_ref("provenance-build-deps").expect("build deps ref"),
        toolchain_refs: vec![synthetic_ref("provenance-build-toolchain").expect("build toolchain ref")],
        build_params: vec!["target=x86_64-linux".to_string()],
        builder_ref: synthetic_ref("provenance-build-builder").expect("build builder ref"),
        nix_derivation_refs: vec![synthetic_ref("provenance-build-derivation").expect("build derivation ref")],
        policy_refs: vec![synthetic_ref("provenance-build-policy").expect("build policy ref")],
        evidence_refs: vec![synthetic_ref("provenance-build-evidence").expect("build evidence ref")],
        out: Some(build_record.clone()),
    })
    .expect("write provenance build record");
    run_provenance_command(ProvenanceCommand::Show {
        artifact: build_record.clone(),
    })
    .expect("show provenance build record");
    assert!(build_record.exists());
    let build_pass = dir.join("build-pass.preserves");
    verify_build_record(&build_record, artifact_ref, &build_pass);
    assert!(build_pass.exists());
    assert_provenance_summary(&build_pass, "decision=pass");
    ProvenanceBuildFixture {
        build_record,
        build_pass,
        actual_ref: synthetic_ref("provenance-actual-artifact").expect("actual ref"),
    }
}

fn reproducible_provenance_passes(dir: &Path, artifact_ref: &str, build: &ProvenanceBuildFixture) {
    let build_record_ref = canonical_hash(&read_preserves_file(&build.build_record).expect("read build record"))
        .expect("build record ref");
    assert!(!build_record_ref.is_empty());
    let reproducible_record = dir.join("reproducible.preserves");
    run_provenance_command(ProvenanceCommand::Record {
        artifact_ref: artifact_ref.to_string(),
        trust_state: molten::lineage_meta::TRUST_STATE_REPRODUCIBLE_VERIFIED.to_string(),
        source_refs: vec![synthetic_ref("provenance-repro-source").expect("repro source ref")],
        dependency_closure_ref: synthetic_ref("provenance-repro-deps").expect("repro deps ref"),
        toolchain_refs: vec![synthetic_ref("provenance-repro-toolchain").expect("repro toolchain ref")],
        builder_ref: synthetic_ref("provenance-repro-builder").expect("repro builder ref"),
        review_refs: Vec::new(),
        test_refs: Vec::new(),
        source_gate_refs: Vec::new(),
        policy_refs: Vec::new(),
        build_record_refs: vec![build_record_ref],
        out: Some(reproducible_record.clone()),
    })
    .expect("write reproducible provenance record");
    let receipt = dir.join("provenance-reproducible-pass.preserves");
    evaluate_provenance_with_build(EvalBuildInput {
        operation: "install",
        artifact_ref,
        provenance_path: reproducible_record,
        build_verification_path: build.build_pass.clone(),
        receipt_out: receipt.clone(),
    });
    assert!(receipt.exists());
    assert_provenance_summary(&receipt, "decision=pass");
}

fn build_mismatch_denies(build: ProvenanceBuildFixture) {
    let build_deny = build.build_record.with_file_name("build-deny.preserves");
    verify_build_record(&build.build_record, &build.actual_ref, &build_deny);
    assert_provenance_summary(&build_deny, "decision=deny");
}

struct EvalRecordInput<'a> {
    operation: &'a str,
    artifact_ref: &'a str,
    provenance_path: PathBuf,
    receipt_out: PathBuf,
}

struct EvalBuildInput<'a> {
    operation: &'a str,
    artifact_ref: &'a str,
    provenance_path: PathBuf,
    build_verification_path: PathBuf,
    receipt_out: PathBuf,
}

struct EvalPathsInput<'a> {
    operation: &'a str,
    artifact_ref: &'a str,
    provenance_paths: Vec<PathBuf>,
    build_verification_paths: Vec<PathBuf>,
    receipt_out: PathBuf,
}

fn evaluate_provenance_record(input: EvalRecordInput<'_>) {
    evaluate_provenance_paths(EvalPathsInput {
        operation: input.operation,
        artifact_ref: input.artifact_ref,
        provenance_paths: vec![input.provenance_path],
        build_verification_paths: Vec::new(),
        receipt_out: input.receipt_out,
    });
}

fn evaluate_provenance_with_build(input: EvalBuildInput<'_>) {
    evaluate_provenance_paths(EvalPathsInput {
        operation: input.operation,
        artifact_ref: input.artifact_ref,
        provenance_paths: vec![input.provenance_path],
        build_verification_paths: vec![input.build_verification_path],
        receipt_out: input.receipt_out,
    });
}

fn evaluate_provenance_paths(input: EvalPathsInput<'_>) {
    run_provenance_command(ProvenanceCommand::Evaluate {
        operation: input.operation.to_string(),
        profile: "node-control".to_string(),
        artifact_ref: input.artifact_ref.to_string(),
        provenance_paths: input.provenance_paths,
        build_verification_paths: input.build_verification_paths,
        prior_diagnostics: Vec::new(),
        receipt_out: Some(input.receipt_out),
    })
    .expect("evaluate provenance");
}

fn verify_build_record(build_record: &Path, actual_artifact_ref: &str, receipt_out: &Path) {
    run_provenance_command(ProvenanceCommand::VerifyBuild {
        build_record: build_record.to_path_buf(),
        actual_artifact_ref: actual_artifact_ref.to_string(),
        prior_diagnostics: Vec::new(),
        receipt_out: Some(receipt_out.to_path_buf()),
    })
    .expect("verify provenance build");
}

fn assert_provenance_summary(receipt: &Path, expected: &str) {
    let summary = molten::lineage_meta::summary(&read_preserves_file(receipt).expect("read provenance receipt"))
        .expect("summarize provenance receipt");
    assert!(summary.contains(expected));
}

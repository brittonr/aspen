// r[verify molten.evidence_gates.no_std_evidence_proof_kernel]
// r[verify molten.evidence_gates.layered_proof_sound_composition]

use super::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn local_ref(label: &str) -> String {
    molten_preserves_core::identity::ContentRef::of_bytes(label.as_bytes()).into_string()
}

fn requirement(id: &str) -> RequirementInput {
    RequirementInput {
        id: id.to_owned(),
        source: "spec.md".to_owned(),
        kind: "evidence".to_owned(),
        changed: true,
    }
}

struct RunSpec<'a> {
    id: &'a str,
    kind: &'a str,
    exit_status: i64,
}

fn run(spec: RunSpec<'_>) -> VerificationRunReceipt {
    build_verification_run_receipt(&VerificationRunInput {
        requirement_id: spec.id.to_owned(),
        coverage_kind: spec.kind.to_owned(),
        target: format!("{}-target", spec.kind),
        argv: vec!["cargo".to_owned(), "test".to_owned()],
        profile_ref: local_ref("profile"),
        toolchain_refs: vec![local_ref("toolchain")],
        exit_status: spec.exit_status,
        stdout_ref: local_ref("stdout"),
        stderr_ref: local_ref("stderr"),
        artifact_refs: vec![local_ref(spec.kind)],
    })
    .expect("verification receipt")
}

struct LayerSpec<'a> {
    id: &'a str,
    role: &'a str,
    decision: &'a str,
    children: &'a [&'a str],
}

fn layer(spec: LayerSpec<'_>) -> LayerInput {
    LayerInput {
        id: spec.id.to_owned(),
        role: spec.role.to_owned(),
        subject_ref: local_ref("subject"),
        decision: spec.decision.to_owned(),
        child_ids: spec.children.iter().map(|child| (*child).to_owned()).collect(),
        evidence_refs: Vec::new(),
        caveats: Vec::new(),
    }
}

fn manifest_for(receipts: &[VerificationRunReceipt]) -> TraceabilityManifest {
    let sources = receipts
        .iter()
        .map(|receipt| ReceiptCoverageSource {
            value: receipt.value.clone(),
            target_exists: true,
        })
        .collect::<Vec<_>>();
    build_traceability_manifest(&TraceabilityInput {
        requirements: vec![requirement("molten.req")],
        coverage: coverage_from_verification_receipts(&sources).expect("coverage"),
        require_receipt_backed: true,
    })
    .expect("manifest")
}

#[test]
fn receipt_backed_positive_and_negative_runs_cover_a_requirement() {
    let manifest = manifest_for(&[
        run(RunSpec {
            id: "molten.req",
            kind: "positive",
            exit_status: 0,
        }),
        run(RunSpec {
            id: "molten.req",
            kind: "negative",
            exit_status: 1,
        }),
    ]);
    assert_eq!(manifest.decision, "pass");
    assert_eq!(manifest.summary.covered, vec!["molten.req".to_owned()]);
    assert_eq!(manifest.manifest_ref, molten_preserves_core::build::canonical_hash(&manifest.value));
    let readback =
        render_verification_readback(&build_verification_readback(&manifest).expect("readback")).expect("render");
    assert!(readback.starts_with("proof-readback decision=pass\n"));
    assert!(traceability_gate_value(&manifest).is_ok());
}

#[test]
fn invalid_runs_and_missing_negatives_deny() {
    let missing = manifest_for(&[run(RunSpec {
        id: "molten.req",
        kind: "positive",
        exit_status: 0,
    })]);
    assert_eq!(missing.decision, "deny");
    assert_eq!(missing.summary.missing_negative, vec!["molten.req".to_owned()]);

    let invalid_negative = run(RunSpec {
        id: "molten.req",
        kind: "negative",
        exit_status: 0,
    });
    assert_eq!(invalid_negative.decision, "deny");
    assert_eq!(invalid_negative.diagnostics, vec!["negative-run-did-not-deny".to_owned()]);
    let denied = manifest_for(&[
        run(RunSpec {
            id: "molten.req",
            kind: "positive",
            exit_status: 0,
        }),
        invalid_negative,
    ]);
    assert_eq!(denied.summary.stale_reference, vec!["molten.req".to_owned()]);
}

#[test]
fn a_receipt_that_drops_its_run_diagnostic_is_refused() {
    let receipt = run(RunSpec {
        id: "molten.req",
        kind: "negative",
        exit_status: 0,
    });
    let forged = encode::verification_run_receipt_value(
        &VerificationRunInput {
            requirement_id: receipt.requirement_id.clone(),
            coverage_kind: receipt.coverage_kind.clone(),
            target: receipt.target.clone(),
            argv: receipt.argv.clone(),
            profile_ref: receipt.profile_ref.clone(),
            toolchain_refs: receipt.toolchain_refs.clone(),
            exit_status: receipt.exit_status,
            stdout_ref: receipt.stdout_ref.clone(),
            stderr_ref: receipt.stderr_ref.clone(),
            artifact_refs: receipt.artifact_refs.clone(),
        },
        "deny",
        &[],
    )
    .expect("forged value");
    assert_eq!(
        parse_verification_run_receipt(&forged),
        Err(KernelError::invalid(
            "verification receipt diagnostics do not match its coverage kind, exit status and artifacts"
        ))
    );
    assert_eq!(parse_verification_run_receipt(&receipt.value).expect("round trip"), receipt);
}

#[test]
fn layered_proofs_deny_cycles_and_denied_children() {
    let sound = build_layered_manifest(&LayeredInput {
        subject_ref: local_ref("subject"),
        layers: vec![
            layer(LayerSpec {
                id: "core",
                role: "pure-core",
                decision: "pass",
                children: &[],
            }),
            layer(LayerSpec {
                id: "gate",
                role: "gate",
                decision: "pass",
                children: &["core"],
            }),
        ],
    })
    .expect("sound manifest");
    assert_eq!(sound.decision, "pass");

    let cyclic = build_layered_manifest(&LayeredInput {
        subject_ref: local_ref("subject"),
        layers: vec![
            layer(LayerSpec {
                id: "release",
                role: "release",
                decision: "pass",
                children: &["replay"],
            }),
            layer(LayerSpec {
                id: "replay",
                role: "replay",
                decision: "pass",
                children: &["release"],
            }),
        ],
    })
    .expect("cyclic manifest");
    assert!(cyclic.diagnostics.contains(&"cycle:release".to_owned()));
    assert!(cyclic.diagnostics.contains(&"cycle:replay".to_owned()));

    let denied_child = build_layered_manifest(&LayeredInput {
        subject_ref: local_ref("subject"),
        layers: vec![
            layer(LayerSpec {
                id: "core",
                role: "pure-core",
                decision: "deny",
                children: &[],
            }),
            layer(LayerSpec {
                id: "gate",
                role: "gate",
                decision: "pass",
                children: &["core"],
            }),
        ],
    })
    .expect("denied child manifest");
    assert_eq!(denied_child.diagnostics, vec!["denied-child-layer:gate:core".to_owned()]);
}

#[test]
fn denied_aggregate_manifest_is_a_divergence_not_coverage() {
    let manifest = build_aggregate_manifest(&AggregateInput {
        manifest_id: "release".to_owned(),
        subject_ref: local_ref("subject"),
        required_obligation_ids: vec!["missing".to_owned()],
        obligations: Vec::new(),
    })
    .expect("aggregate manifest");
    assert_eq!(manifest.decision, "deny");
    match coverage_from_aggregate_manifest(&manifest, TargetPresence::Present) {
        Err(KernelError::Divergence(divergence)) => {
            assert_eq!(divergence.kind, "aggregate-proof-denied");
            assert_eq!(divergence.actual, "deny");
        }
        other => panic!("expected a divergence, got {other:?}"),
    }
}

#[test]
fn deny_path_matrix_requires_every_class() {
    let matrix = build_deny_path_matrix(&DenyPathMatrixInput {
        gate: "release".to_owned(),
        subject_ref: local_ref("subject"),
        cases: vec![DenyPathCaseInput {
            class: "denied-mutation".to_owned(),
            fixture_ref: local_ref("fixture"),
            expected_decision: "deny".to_owned(),
            before_state_ref: Some(local_ref("before")),
            after_state_ref: Some(local_ref("after")),
            no_mutation_ref: None,
        }],
    })
    .expect("deny path matrix");
    assert_eq!(matrix.decision, "deny");
    assert!(matrix.diagnostics.contains(&"missing-no-mutation-evidence:denied-mutation".to_owned()));
    assert!(matrix.diagnostics.contains(&"missing-deny-class:stale-ref".to_owned()));
}

#[test]
fn requirement_markers_are_extracted_and_validated() {
    let sources = [SpecSource {
        source: "spec.md".to_owned(),
        markdown: "r[molten.b] text r[molten.a] r[molten.b]".to_owned(),
        changed: false,
        default_kind: "evidence".to_owned(),
    }];
    let ids: Vec<String> =
        requirements_from_sources(&sources).expect("requirements").into_iter().map(|r| r.id).collect();
    assert_eq!(ids, ["molten.a", "molten.b"]);
    let unterminated = [SpecSource {
        markdown: "r[molten.open".to_owned(),
        ..sources[0].clone()
    }];
    assert_eq!(
        requirements_from_sources(&unterminated),
        Err(KernelError::invalid("unterminated requirement marker r[...]"))
    );
}

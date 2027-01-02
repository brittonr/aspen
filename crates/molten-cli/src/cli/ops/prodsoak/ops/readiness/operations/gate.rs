pub(in super::super) fn release_candidate_gate(
    args: super::super::super::super::def::ops::ReleaseCandidateGateArgs,
) -> super::super::super::Outcome<super::super::Emission> {
    let rust_validation_bindings = parse_candidate_evidence_bindings("Rust validation", args.rust_validation_bindings)?;
    let nextest_bindings = parse_candidate_evidence_bindings("nextest", args.nextest_bindings)?;
    let nix_check_bindings = parse_candidate_evidence_bindings("Nix check", args.nix_check_bindings)?;
    let cairn_validation_bindings =
        parse_candidate_evidence_bindings("Cairn validation", args.cairn_validation_bindings)?;
    let octet_bindings = parse_candidate_evidence_bindings("Octet", args.octet_bindings)?;
    let dogfood_bindings = parse_candidate_evidence_bindings("dogfood", args.dogfood_bindings)?;
    let bundle_verify_bindings =
        parse_candidate_evidence_bindings("release bundle verify", args.bundle_verify_bindings)?;
    let promotion_bindings = parse_candidate_evidence_bindings("promotion", args.promotion_bindings)?;
    let export_verify_bindings = parse_candidate_evidence_bindings("export verify", args.export_verify_bindings)?;
    let pilot_decision_bindings = parse_candidate_evidence_bindings("pilot decision", args.pilot_decision_bindings)?;
    let rust_validation_evidence = borrow_candidate_evidence_bindings(&rust_validation_bindings);
    let nextest_evidence = borrow_candidate_evidence_bindings(&nextest_bindings);
    let nix_check_evidence = borrow_candidate_evidence_bindings(&nix_check_bindings);
    let cairn_validation_evidence = borrow_candidate_evidence_bindings(&cairn_validation_bindings);
    let octet_evidence = borrow_candidate_evidence_bindings(&octet_bindings);
    let dogfood_evidence = borrow_candidate_evidence_bindings(&dogfood_bindings);
    let bundle_verify_evidence = borrow_candidate_evidence_bindings(&bundle_verify_bindings);
    let promotion_evidence = borrow_candidate_evidence_bindings(&promotion_bindings);
    let export_verify_evidence = borrow_candidate_evidence_bindings(&export_verify_bindings);
    let pilot_decision_evidence = borrow_candidate_evidence_bindings(&pilot_decision_bindings);
    let value = molten::launch::release_candidate_gate_value(&molten::launch::ReleaseCandidateGateInput {
        decision: &args.decision,
        candidate: &args.candidate,
        source_ref: &args.source_ref,
        rust_validation_evidence: &rust_validation_evidence,
        nextest_evidence: &nextest_evidence,
        nix_check_evidence: &nix_check_evidence,
        cairn_validation_evidence: &cairn_validation_evidence,
        octet_evidence: &octet_evidence,
        dogfood_evidence: &dogfood_evidence,
        bundle_verify_evidence: &bundle_verify_evidence,
        promotion_evidence: &promotion_evidence,
        export_verify_evidence: &export_verify_evidence,
        source_gate_status: &args.source_gate_status,
        source_gate_caveats: &args.source_gate_caveats,
        pilot_decision_evidence: &pilot_decision_evidence,
        diagnostics: &args.diagnostics,
    })?;
    debug_assert!(value.is_record());
    debug_assert_eq!(rust_validation_evidence.len(), rust_validation_bindings.len());
    Ok(super::super::Emission {
        value,
        out: args.out,
        kind: "release-candidate-gate",
        subject: args.candidate,
        decision: args.decision,
    })
}

struct OwnedCandidateEvidenceBinding {
    artifact_ref: String,
    source_ref: String,
}

fn parse_candidate_evidence_bindings(
    label: &'static str,
    values: Vec<String>,
) -> super::super::super::Outcome<Vec<OwnedCandidateEvidenceBinding>> {
    const BINDING_SEPARATOR: char = '@';
    let expected_len = values.len();
    let parsed: Vec<OwnedCandidateEvidenceBinding> = values
        .into_iter()
        .map(|value| {
            let Some((artifact_ref, source_ref)) = value.split_once(BINDING_SEPARATOR) else {
                return Err(molten::failures::Failure::invalid_harness(format!(
                    "production readiness {label} binding must use ARTIFACT_REF@SOURCE_REF"
                )));
            };
            if artifact_ref.trim().is_empty() || source_ref.trim().is_empty() {
                return Err(molten::failures::Failure::invalid_harness(format!(
                    "production readiness {label} binding members must not be empty"
                )));
            }
            Ok(OwnedCandidateEvidenceBinding {
                artifact_ref: artifact_ref.to_string(),
                source_ref: source_ref.to_string(),
            })
        })
        .collect::<super::super::super::Outcome<Vec<_>>>()?;
    debug_assert_eq!(parsed.len(), expected_len);
    debug_assert!(parsed.iter().all(|b| !b.artifact_ref.is_empty() && !b.source_ref.is_empty()));
    Ok(parsed)
}

fn borrow_candidate_evidence_bindings(
    bindings: &[OwnedCandidateEvidenceBinding],
) -> Vec<molten::launch::CandidateEvidenceBinding<'_>> {
    bindings
        .iter()
        .map(|binding| molten::launch::CandidateEvidenceBinding {
            artifact_ref: &binding.artifact_ref,
            source_ref: &binding.source_ref,
        })
        .collect()
}

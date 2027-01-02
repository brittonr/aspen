use super::super::*;

pub struct ReleasePromotionSummaryInput<'a> {
    pub output_path: &'a Path,
    pub signed_keys: &'a [SignedReceiptKey],
    pub signed_key_revocations: &'a [SignedReceiptKeyRevocation],
    pub signed_trust_root: &'a str,
    pub signed_signer: Option<&'a str>,
    pub signed_key_ref: Option<&'a str>,
    pub signed_key_id: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleasePromotionSummary {
    pub summary_ref: String,
    pub decision: String,
    pub promotion_ref: String,
    pub signed_envelope_ref: String,
    pub signed_subject_ref: String,
    pub signed_key_ref: String,
    pub bundle_verify_ref: String,
    pub source_ref: String,
    pub octet_ref: String,
    pub cairn_ref: String,
    pub diagnostics: Vec<String>,
    pub checks: Vec<(String, String)>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseExportManifestInput<'a> {
    pub output_path: &'a Path,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseExportManifest {
    pub manifest_ref: String,
    pub output_path_ref: String,
    pub promotion_summary_ref: String,
    pub member_refs: Vec<(String, String)>,
    pub checks: Vec<(String, String)>,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseExportVerifyInput<'a> {
    pub manifest_value: Option<&'a IoValue>,
    pub member_refs: &'a [(String, String)],
    pub archive_diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReleaseWorkflowStateInput<'a> {
    pub required_stage: &'a str,
    pub dogfood_report_ref: Option<&'a str>,
    pub dogfood_report_decision: &'a str,
    pub release_gate_ref: Option<&'a str>,
    pub bundle_ref: Option<&'a str>,
    pub bundle_verify_ref: Option<&'a str>,
    pub bundle_verify_decision: &'a str,
    pub signed_member_refs: &'a [String],
    pub required_signed_member_refs: &'a [String],
    pub promotion_ref: Option<&'a str>,
    pub promotion_decision: &'a str,
    pub signed_promotion_ref: Option<&'a str>,
    pub signed_promotion_subject_ref: Option<&'a str>,
    pub summary_ref: Option<&'a str>,
    pub summary_decision: &'a str,
    pub summary_promotion_ref: Option<&'a str>,
    pub export_manifest_ref: Option<&'a str>,
    pub export_manifest_summary_ref: Option<&'a str>,
    pub export_verify_ref: Option<&'a str>,
    pub export_verify_decision: &'a str,
    pub export_verify_manifest_ref: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseWorkflowStateDecision {
    pub decision: String,
    pub completed_stages: Vec<String>,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReleaseEvidenceBoundaryInput<'a> {
    pub operation: &'a str,
    pub release_receipt_refs: &'a [String],
    pub authority_refs: &'a [String],
    pub policy_refs: &'a [String],
    pub provenance_refs: &'a [String],
    pub source_gate_refs: &'a [String],
    pub retention_refs: &'a [String],
    pub resource_refs: &'a [String],
    pub transport_refs: &'a [String],
    pub destructive_operation_refs: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseEvidenceBoundaryDecision {
    pub decision: String,
    pub diagnostics: Vec<String>,
}

pub(in super::super) struct NixObservation {
    pub(in super::super) observed: ObservedNixDogfoodOutput,
    pub(in super::super) is_output_observed: bool,
}

pub(in super::super) fn fallback_output(
    output: OutputPathIdentity,
    bundle: &ReleaseEvidenceBundle,
) -> ObservedReleaseBundleOutput {
    ObservedReleaseBundleOutput {
        output_path: output.path,
        output_path_ref: output.path_ref,
        report_ref: bundle.report_ref.clone(),
        release_gate_ref: bundle.release_gate_ref.clone(),
        replay_verify_ref: bundle.replay_verify_ref.clone(),
        replay_index_ref: bundle.replay_index_ref.clone(),
        nix_evidence_ref: bundle.nix_evidence_ref.clone(),
        nix_verify_ref: bundle.nix_verify_ref.clone(),
        summary_ref: bundle.summary_ref.clone(),
        nextest_marker_ref: bundle.nextest_marker_ref.clone(),
        nextest_check_path: bundle.nextest_check_path.clone(),
        member_refs: bundle.member_refs.clone(),
    }
}

pub(in super::super) fn observed_or_fallback(
    output_path: &Path,
    bundle: &ReleaseEvidenceBundle,
    diagnostics: &mut impl PushLimited<String>,
) -> Result<BundleObservation> {
    let output_path_string = output_path.display().to_string();
    let fallback_output_path_ref =
        raw_text_ref(HashDomain("molten.operator.nix-dogfood-output-path.v1"), &output_path_string);
    debug_assert!(!fallback_output_path_ref.is_empty());
    debug_assert!(!bundle.report_ref.is_empty());
    match observe_release_bundle_output(output_path) {
        Ok(observed) => Ok(BundleObservation {
            observed,
            is_output_observed: true,
        }),
        Err(error) => {
            diagnostics.push_limited_value(
                format!("release evidence bundle output observation failed: {error}"),
                MAX_OPERATOR_DIAGNOSTICS,
                "release evidence bundle verify diagnostics",
            )?;
            Ok(BundleObservation {
                observed: fallback_output(
                    OutputPathIdentity {
                        path: output_path_string,
                        path_ref: fallback_output_path_ref,
                    },
                    bundle,
                ),
                is_output_observed: false,
            })
        }
    }
}

pub(in super::super) fn fallback_nix_output(
    output: OutputPathIdentity,
    evidence: &NixDogfoodEvidence,
) -> ObservedNixDogfoodOutput {
    ObservedNixDogfoodOutput {
        output_path: output.path,
        output_path_ref: output.path_ref,
        report_ref: evidence.report_ref.clone(),
        release_gate_ref: evidence.release_gate_ref.clone(),
        replay_verify_ref: evidence.replay_verify_ref.clone(),
        replay_index_ref: evidence.replay_index_ref.clone(),
        summary_ref: evidence.summary_ref.clone(),
        nextest_marker_ref: evidence.nextest_marker_ref.clone(),
        nextest_check_path: evidence.nextest_check_path.clone(),
        file_refs: evidence.file_refs.clone(),
    }
}

pub fn nix_dogfood_release_evidence_value(input: &NixDogfoodEvidenceInput<'_>) -> Result<IoValue> {
    let observed = observe_nix_dogfood_output(input.output_path)?;
    debug_assert!(!observed.output_path_ref.is_empty());
    debug_assert!(!observed.report_ref.is_empty());
    Ok(crate::codec::record("nix-dogfood-release-evidence-v1", vec![
        crate::codec::string(crate::codec::OPERATOR_NIX_DOGFOOD_EVIDENCE_SCHEMA),
        crate::codec::record("output-path", vec![
            crate::codec::string(observed.output_path.as_str()),
            crate::codec::string(&observed.output_path_ref),
        ]),
        crate::codec::record("report", vec![crate::codec::string(&observed.report_ref)]),
        crate::codec::record("release-gate", vec![crate::codec::string(&observed.release_gate_ref)]),
        crate::codec::record("replay-verify", vec![crate::codec::string(&observed.replay_verify_ref)]),
        crate::codec::record("replay-index", vec![crate::codec::string(&observed.replay_index_ref)]),
        crate::codec::record("summary", vec![crate::codec::string(&observed.summary_ref)]),
        crate::codec::record("nextest", vec![
            crate::codec::string(&observed.nextest_marker_ref),
            crate::codec::string(observed.nextest_check_path.as_str()),
        ]),
        crate::codec::record("files", vec![file_refs_sequence(&observed.file_refs)]),
        checks_value_from_pairs(&[
            ("dogfood-report-pass", "pass"),
            ("release-gate-ref-bound", "pass"),
            ("replay-verify-ref-bound", "pass"),
            ("replay-index-ref-bound", "pass"),
            ("replay-index-is-evidence-only", "pass"),
            ("nix-output-path-bound", "pass"),
            ("nextest-dependency-bound", "pass"),
            ("release-evidence-only", "pass"),
            ("no-text-oracle", "pass"),
        ]),
    ]))
}

pub fn parse_nix_dogfood_evidence(value: &IoValue) -> Result<NixDogfoodEvidence> {
    let fields = value
        .collect_simple_record("nix-dogfood-release-evidence-v1", Some(10))
        .ok_or_else(|| Failure::invalid_harness("expected <nix-dogfood-release-evidence-v1 ...>"))?;
    let ctx = Context("Nix dogfood evidence");
    require_schema(&fields[0], crate::codec::OPERATOR_NIX_DOGFOOD_EVIDENCE_SCHEMA, ctx)?;
    let output_path = crate::codec::value_to_iovalue(&fields[1]);
    let output_fields = simple_record(&output_path, "output-path", 2)?;
    let nextest = crate::codec::value_to_iovalue(&fields[7]);
    let nextest_fields = simple_record(&nextest, "nextest", 2)?;
    let checks = parse_checks(&fields[9])?;
    require_check(&checks, "replay-verify-ref-bound", ctx)?;
    require_check(&checks, "replay-index-ref-bound", ctx)?;
    require_check(&checks, "replay-index-is-evidence-only", ctx)?;
    require_check(&checks, "release-evidence-only", ctx)?;
    require_check(&checks, "no-text-oracle", ctx)?;
    debug_assert!(checks.len() >= 5);
    debug_assert!(!checks.is_empty());
    Ok(NixDogfoodEvidence {
        evidence_ref: crate::codec::canonical_hash(value)?,
        output_path: required_string(&output_fields[0], "Nix dogfood output path")?,
        output_path_ref: required_ref(&output_fields[1], "Nix dogfood output path ref")?,
        report_ref: record_ref(&fields[2], "report")?,
        release_gate_ref: record_ref(&fields[3], "release-gate")?,
        replay_verify_ref: record_ref(&fields[4], "replay-verify")?,
        replay_index_ref: record_ref(&fields[5], "replay-index")?,
        summary_ref: record_ref(&fields[6], "summary")?,
        nextest_marker_ref: required_ref(&nextest_fields[0], "Nix dogfood nextest marker ref")?,
        nextest_check_path: required_string(&nextest_fields[1], "Nix dogfood nextest check path")?,
        file_refs: record_file_refs(&fields[8], "files")?,
        checks,
        value: value.clone(),
    })
}

//! Canonical hardening receipt values.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod items;

use items::*;

use super::model::*;
use super::vocabulary::*;
use crate::denial::*;

const BOUNDARY_COVERAGE_GATE_SCHEMA: &str = "molten.testing.boundary-coverage-gate.v1";
const EVIDENCE_MATRIX_SCHEMA: &str = "molten.testing.evidence-matrix.v1";
const CI_TEST_RUN_RECEIPT_SCHEMA: &str = "molten.testing.ci-test-run-receipt.v1";
const TAMPER_MATRIX_SCHEMA: &str = "molten.testing.tamper-negative-matrix.v1";
const HEGEL_COUNTEREXAMPLE_SCHEMA: &str = "molten.testing.hegel-counterexample-fixture.v1";
const HEGEL_PROMOTION_SCHEMA: &str = "molten.testing.hegel-counterexample-promotion.v1";
const REPLAY_SMOKE_SCHEMA: &str = "molten.testing.replay-smoke-gate.v1";
const NEXTEST_PROFILE_MATRIX_SCHEMA: &str = "molten.testing.nextest-profile-matrix.v1";
const CLI_RECEIPT_FIRST_SCHEMA: &str = "molten.testing.cli-receipt-first-gate.v1";

fn caveats(caveats: &[&str]) -> Result<molten_preserves_core::model::PackedValue> {
    let owned = caveats.iter().map(|caveat| (*caveat).to_owned()).collect::<Vec<_>>();
    Ok(field_sequence("caveats", string_values(&owned)?))
}

pub(super) fn boundary_gate_value(
    input: &BoundaryCoverageGateInput,
    decision: &str,
    observed: &[String],
    missing: &[String],
    diagnostics: &[String],
) -> Result<molten_preserves_core::model::PackedValue> {
    Ok(molten_preserves_core::build::record("boundary-coverage-gate-v1", vec![
        molten_preserves_core::build::string(BOUNDARY_COVERAGE_GATE_SCHEMA),
        field_string(molten_preserves_core::view::FieldLabel("decision"), decision),
        field_string(molten_preserves_core::view::FieldLabel("report-ref"), &input.report_ref),
        field_string(molten_preserves_core::view::FieldLabel("suite-ref"), &input.suite_ref),
        field_sequence("required", boundary_requirement_values(&input.required)),
        field_sequence("observed", boundary_observation_values(&input.observed)),
        field_sequence("observed-classes", string_values(observed)?),
        field_sequence("missing", string_values(missing)?),
        field_sequence("exemptions", boundary_exemption_values(&input.exemptions)),
        field_sequence("diagnostics", string_values(diagnostics)?),
        caveats(&[EVIDENCE_ONLY_CAVEAT, DIAGNOSTIC_VIEW_CAVEAT])?,
    ]))
}

pub(super) fn matrix_value(
    input: &MatrixInput,
    decision: &str,
    missing_positive: &[String],
    missing_negative: &[String],
    diagnostics: &[String],
) -> Result<molten_preserves_core::model::PackedValue> {
    Ok(molten_preserves_core::build::record("evidence-matrix-v1", vec![
        molten_preserves_core::build::string(EVIDENCE_MATRIX_SCHEMA),
        field_string(molten_preserves_core::view::FieldLabel("decision"), decision),
        field_sequence("entries", matrix_entry_values(&input.entries)?),
        field_sequence("exemptions", matrix_exemption_values(&input.exemptions)),
        field_sequence("missing-positive", string_values(missing_positive)?),
        field_sequence("missing-negative", string_values(missing_negative)?),
        field_sequence("diagnostics", string_values(diagnostics)?),
        caveats(&[EVIDENCE_ONLY_CAVEAT, DIAGNOSTIC_VIEW_CAVEAT])?,
    ]))
}

pub(super) fn ci_test_run_value(
    input: &CiTestRunInput,
    decision: &str,
    diagnostics: &[String],
) -> Result<molten_preserves_core::model::PackedValue> {
    let counts = &input.counts;
    Ok(molten_preserves_core::build::record("ci-test-run-receipt-v1", vec![
        molten_preserves_core::build::string(CI_TEST_RUN_RECEIPT_SCHEMA),
        field_string(molten_preserves_core::view::FieldLabel("decision"), decision),
        field_string(molten_preserves_core::view::FieldLabel("source-ref"), &input.source_ref),
        field_string(molten_preserves_core::view::FieldLabel("profile-id"), &input.profile_id),
        field_string(molten_preserves_core::view::FieldLabel("command-surface"), &input.command_surface),
        field_string(molten_preserves_core::view::FieldLabel("nextest-config-ref"), &input.nextest_config_ref),
        field_string(molten_preserves_core::view::FieldLabel("cargo-metadata-ref"), &input.cargo_metadata_ref),
        field_string(molten_preserves_core::view::FieldLabel("binaries-metadata-ref"), &input.binaries_metadata_ref),
        field_string(molten_preserves_core::view::FieldLabel("junit-ref"), &input.junit_ref),
        molten_preserves_core::build::record("counts", vec![
            field_u64("total", counts.total),
            field_u64("passed", counts.passed),
            field_u64("failed", counts.failed),
            field_u64("skipped", counts.skipped),
        ]),
        field_sequence("diagnostics", string_values(diagnostics)?),
        field_sequence("caveats", string_values(&input.caveats)?),
    ]))
}

pub(super) fn tamper_matrix_value(
    input: &TamperMatrixInput,
    decision: &str,
    diagnostics: &[String],
) -> Result<molten_preserves_core::model::PackedValue> {
    Ok(molten_preserves_core::build::record("tamper-negative-matrix-v1", vec![
        molten_preserves_core::build::string(TAMPER_MATRIX_SCHEMA),
        field_string(molten_preserves_core::view::FieldLabel("decision"), decision),
        field_string(molten_preserves_core::view::FieldLabel("subject"), &input.subject_ref),
        field_sequence("families", tamper_family_values(&input.families)),
        field_sequence("cases", tamper_case_values(&input.cases)),
        field_sequence("diagnostics", string_values(diagnostics)?),
        caveats(&[EVIDENCE_ONLY_CAVEAT])?,
    ]))
}

pub(super) fn hegel_fixture_value(
    input: &HegelCounterexampleInput,
    decision: &str,
    diagnostics: &[String],
) -> Result<molten_preserves_core::model::PackedValue> {
    Ok(molten_preserves_core::build::record("hegel-counterexample-fixture-v1", vec![
        molten_preserves_core::build::string(HEGEL_COUNTEREXAMPLE_SCHEMA),
        field_string(molten_preserves_core::view::FieldLabel("decision"), decision),
        field_string(molten_preserves_core::view::FieldLabel("property-id"), &input.property_id),
        field_sequence("requirements", string_values(&input.requirement_ids)?),
        field_string(molten_preserves_core::view::FieldLabel("generator-profile-ref"), &input.generator_profile_ref),
        field_string(molten_preserves_core::view::FieldLabel("generation-seed"), &input.generation_seed),
        field_sequence("shrink-path", string_values(&input.shrink_path)?),
        field_string(molten_preserves_core::view::FieldLabel("shrunk-input-ref"), &input.shrunk_input_ref),
        field_string(molten_preserves_core::view::FieldLabel("replay-identity-ref"), &input.replay_identity_ref),
        field_sequence("trace-refs", string_values(&input.trace_refs)?),
        field_sequence("receipt-refs", string_values(&input.receipt_refs)?),
        field_string(molten_preserves_core::view::FieldLabel("confidentiality"), &input.confidentiality),
        field_sequence("diagnostics", string_values(diagnostics)?),
        caveats(&[EVIDENCE_ONLY_CAVEAT])?,
    ]))
}

pub(super) fn hegel_promotion_value(
    input: &HegelPromotionInput,
    decision: &str,
    diagnostics: &[String],
) -> Result<molten_preserves_core::model::PackedValue> {
    Ok(molten_preserves_core::build::record("hegel-counterexample-promotion-v1", vec![
        molten_preserves_core::build::string(HEGEL_PROMOTION_SCHEMA),
        field_string(molten_preserves_core::view::FieldLabel("decision"), decision),
        field_string(molten_preserves_core::view::FieldLabel("source-fixture-ref"), &input.source_fixture_ref),
        field_string(molten_preserves_core::view::FieldLabel("new-suite-entry-ref"), &input.new_suite_entry_ref),
        field_string(molten_preserves_core::view::FieldLabel("review-ref"), &input.review_ref),
        field_string(molten_preserves_core::view::FieldLabel("property-id"), &input.property_id),
        field_string(molten_preserves_core::view::FieldLabel("reason"), &input.reason),
        field_string(molten_preserves_core::view::FieldLabel("status"), &input.status),
        field_sequence("diagnostics", string_values(diagnostics)?),
    ]))
}

pub(super) fn replay_smoke_value(
    input: &ReplaySmokeInput,
    decision: &str,
    diagnostics: &[String],
) -> Result<molten_preserves_core::model::PackedValue> {
    Ok(molten_preserves_core::build::record("replay-smoke-gate-v1", vec![
        molten_preserves_core::build::string(REPLAY_SMOKE_SCHEMA),
        field_string(molten_preserves_core::view::FieldLabel("decision"), decision),
        field_string(molten_preserves_core::view::FieldLabel("suite-id"), &input.suite_id),
        field_string(molten_preserves_core::view::FieldLabel("eligibility"), &input.eligibility),
        field_sequence("runs", replay_run_values(&input.runs)?),
        field_sequence("variance", string_values(&input.variance)?),
        field_sequence("diagnostic-caveats", string_values(&input.diagnostic_caveats)?),
        field_sequence("diagnostics", string_values(diagnostics)?),
        caveats(&[EVIDENCE_ONLY_CAVEAT, DIAGNOSTIC_VIEW_CAVEAT])?,
    ]))
}

pub(super) fn nextest_profile_matrix_value(
    input: &NextestProfileMatrixInput,
    decision: &str,
    diagnostics: &[String],
) -> Result<molten_preserves_core::model::PackedValue> {
    Ok(molten_preserves_core::build::record("nextest-profile-matrix-v1", vec![
        molten_preserves_core::build::string(NEXTEST_PROFILE_MATRIX_SCHEMA),
        field_string(molten_preserves_core::view::FieldLabel("decision"), decision),
        field_sequence("profiles", profile_values(&input.profiles)?),
        field_sequence("diagnostics", string_values(diagnostics)?),
        caveats(&[EVIDENCE_ONLY_CAVEAT, DIAGNOSTIC_VIEW_CAVEAT])?,
    ]))
}

pub(super) fn cli_receipt_first_value(
    input: &CliReceiptFirstInput,
    decision: &str,
    diagnostics: &[String],
) -> Result<molten_preserves_core::model::PackedValue> {
    Ok(molten_preserves_core::build::record("cli-receipt-first-gate-v1", vec![
        molten_preserves_core::build::string(CLI_RECEIPT_FIRST_SCHEMA),
        field_string(molten_preserves_core::view::FieldLabel("decision"), decision),
        field_string(molten_preserves_core::view::FieldLabel("command"), &input.command),
        field_bool("evidence-bearing", input.evidence_bearing),
        field_sequence("canonical-artifacts", string_values(&input.canonical_artifact_refs)?),
        field_sequence("rendered-output-kinds", string_values(&input.rendered_output_kinds)?),
        field_bool("negative-case", input.negative_case),
        field_string(
            molten_preserves_core::view::FieldLabel("failure-artifact-ref"),
            input.failure_artifact_ref.as_deref().unwrap_or("none"),
        ),
        field_sequence("diagnostics", string_values(diagnostics)?),
        caveats(&[DIAGNOSTIC_VIEW_CAVEAT, EVIDENCE_ONLY_CAVEAT])?,
    ]))
}

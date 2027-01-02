//! Field and item values shared by the hardening receipts.

use crate::denial::*;
use crate::hardening::model::*;
use crate::hardening::vocabulary::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) fn field_string(
    label: molten_preserves_core::view::FieldLabel<'_>,
    value: &str,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label.as_str(), vec![molten_preserves_core::build::string(value)])
}

pub(super) fn field_u64(label: &str, value: u64) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label, vec![molten_preserves_core::build::u64_value(value)])
}

pub(super) fn field_sequence(
    label: &str,
    values: Vec<molten_preserves_core::model::PackedValue>,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label, vec![molten_preserves_core::build::sequence(values)])
}

pub(super) fn field_bool(label: &str, value: bool) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label, vec![molten_preserves_core::build::bool_value(
        molten_preserves_core::build::BooleanAtom::from(value),
    )])
}

/// Bounded, non-empty strings as string values.
pub(super) fn string_values(values: &[String]) -> Result<Vec<molten_preserves_core::model::PackedValue>> {
    ensure_bound(values.len(), "string values")?;
    values
        .iter()
        .try_for_each(|value| validate_text(molten_preserves_core::view::FieldLabel("string value"), value))?;
    Ok(values.iter().map(molten_preserves_core::build::string).collect())
}

fn fields(label: &str, pairs: &[(&str, &str)]) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(
        label,
        pairs
            .iter()
            .map(|(name, value)| field_string(molten_preserves_core::view::FieldLabel(name), value))
            .collect(),
    )
}

pub(super) fn boundary_requirement_values(
    values: &[BoundaryRequirementInput],
) -> Vec<molten_preserves_core::model::PackedValue> {
    values
        .iter()
        .map(|item| {
            fields("boundary-requirement", &[
                ("class", &item.class),
                ("polarity", &item.polarity),
                ("requirement", &item.requirement_id),
            ])
        })
        .collect()
}

pub(super) fn boundary_observation_values(
    values: &[BoundaryObservationInput],
) -> Vec<molten_preserves_core::model::PackedValue> {
    values
        .iter()
        .map(|item| {
            fields("boundary-observation", &[
                ("class", &item.class),
                ("polarity", &item.polarity),
                ("requirement", &item.requirement_id),
                ("evidence-ref", &item.evidence_ref),
            ])
        })
        .collect()
}

pub(super) fn boundary_exemption_values(
    values: &[BoundaryCoverageExemptionInput],
) -> Vec<molten_preserves_core::model::PackedValue> {
    values
        .iter()
        .map(|item| {
            fields("boundary-exemption", &[
                ("class", &item.class),
                ("reason", &item.reason),
                ("evidence-ref", &item.evidence_ref),
                ("scope", &item.scope),
                ("caveat", &item.caveat),
            ])
        })
        .collect()
}

pub(super) fn matrix_entry_values(
    values: &[MatrixEntryInput],
) -> Result<Vec<molten_preserves_core::model::PackedValue>> {
    values
        .iter()
        .map(|item| {
            Ok(molten_preserves_core::build::record("entry", vec![
                field_string(molten_preserves_core::view::FieldLabel("requirement"), &item.requirement_id),
                field_string(molten_preserves_core::view::FieldLabel("coverage-kind"), &item.coverage_kind),
                field_string(molten_preserves_core::view::FieldLabel("evidence-scope"), &item.evidence_scope),
                field_string(molten_preserves_core::view::FieldLabel("target"), &item.target),
                field_string(molten_preserves_core::view::FieldLabel("command"), &item.command),
                field_sequence("artifact-refs", string_values(&item.artifact_refs)?),
                field_string(
                    molten_preserves_core::view::FieldLabel("receipt-ref"),
                    item.receipt_ref.as_deref().unwrap_or("none"),
                ),
                field_sequence("caveats", string_values(&item.caveats)?),
            ]))
        })
        .collect()
}

pub(super) fn matrix_exemption_values(
    values: &[MatrixExemptionInput],
) -> Vec<molten_preserves_core::model::PackedValue> {
    values
        .iter()
        .map(|item| {
            fields("exemption", &[
                ("requirement", &item.requirement_id),
                ("reason", &item.reason),
                ("evidence-ref", &item.evidence_ref),
                ("scope", &item.scope),
                ("review-note", &item.review_note),
            ])
        })
        .collect()
}

pub(super) fn tamper_family_values(values: &[TamperFamilyInput]) -> Vec<molten_preserves_core::model::PackedValue> {
    values
        .iter()
        .map(|item| {
            fields("family", &[
                ("family", &item.family),
                ("control-ref", &item.control_ref),
                ("parser", &item.parser),
                ("gate", &item.gate),
            ])
        })
        .collect()
}

pub(super) fn tamper_case_values(values: &[TamperCaseInput]) -> Vec<molten_preserves_core::model::PackedValue> {
    values
        .iter()
        .map(|item| {
            fields("case", &[
                ("family", &item.family),
                ("mutation", &item.mutation),
                ("fixture-ref", &item.fixture_ref),
                ("expected-diagnostic", &item.expected_diagnostic),
                ("decision", &item.decision),
                ("pass-evidence-ref", item.pass_evidence_ref.as_deref().unwrap_or("none")),
            ])
        })
        .collect()
}

pub(super) fn replay_run_values(
    values: &[ReplaySmokeRunInput],
) -> Result<Vec<molten_preserves_core::model::PackedValue>> {
    values
        .iter()
        .map(|item| {
            Ok(molten_preserves_core::build::record("run", vec![
                field_string(molten_preserves_core::view::FieldLabel("role"), &item.role),
                field_string(molten_preserves_core::view::FieldLabel("report-ref"), &item.report_ref),
                field_string(molten_preserves_core::view::FieldLabel("final-state-ref"), &item.final_state_ref),
                field_string(molten_preserves_core::view::FieldLabel("effect-log-ref"), &item.effect_log_ref),
                field_string(molten_preserves_core::view::FieldLabel("trace-ref"), &item.trace_ref),
                field_sequence("diagnostics", string_values(&item.diagnostics)?),
            ]))
        })
        .collect()
}

pub(super) fn profile_values(
    values: &[SemanticProfileInput],
) -> Result<Vec<molten_preserves_core::model::PackedValue>> {
    values
        .iter()
        .map(|item| {
            Ok(molten_preserves_core::build::record("profile", vec![
                field_string(molten_preserves_core::view::FieldLabel("profile-id"), &item.profile_id),
                field_string(molten_preserves_core::view::FieldLabel("evidence-scope"), &item.evidence_scope),
                field_string(molten_preserves_core::view::FieldLabel("command-surface"), &item.command_surface),
                field_string(molten_preserves_core::view::FieldLabel("filter-expression"), &item.filter_expression),
                field_string(molten_preserves_core::view::FieldLabel("retry-policy"), &item.retry_policy),
                field_sequence("expected-artifacts", string_values(&item.expected_artifacts)?),
                field_string(molten_preserves_core::view::FieldLabel("expected-junit-path"), &item.expected_junit_path),
                field_string(molten_preserves_core::view::FieldLabel("cost-class"), &item.cost_class),
                field_sequence("caveats", string_values(&item.caveats)?),
                field_sequence("excluded-partitions", string_values(&item.excluded_partitions)?),
                field_bool("platform-required", item.platform_required),
                field_bool("platform-available", item.platform_available),
            ]))
        })
        .collect()
}

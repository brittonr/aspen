//! `catalog-summary-v1` and `catalog-view-v1` values.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::failure::*;
use crate::inventory::fields::*;
use crate::inventory::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The fields of one artifact's catalog summary.
#[derive(Debug, Clone, Copy)]
pub struct SummaryValueInput<'a> {
    pub artifact_ref: &'a str,
    pub artifact_kind: &'a str,
    pub payload_ref: &'a str,
    pub name_refs: &'a [String],
    pub schema_refs: &'a [String],
    pub dependency_refs: &'a [String],
    pub dependent_refs: &'a [String],
    pub effect_manifest_ref: Option<&'a str>,
    pub policy_refs: &'a [String],
    pub evidence_refs: &'a [String],
    pub classifications: &'a [String],
    pub visibility_decision: &'a str,
    pub redaction_profile_ref: Option<&'a str>,
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn summary_value(input: &SummaryValueInput<'_>) -> Result<PackedValue> {
    validate_summary_input(input)?;
    debug_assert!(!input.artifact_ref.is_empty());
    debug_assert!(!input.artifact_kind.is_empty());
    Ok(record("catalog-summary-v1", vec![
        string(CATALOG_SUMMARY_SCHEMA),
        record("artifact", vec![
            string(input.artifact_ref),
            string(input.artifact_kind),
            string(input.payload_ref),
        ]),
        record("names", vec![refs_sequence(input.name_refs)]),
        record("schemas", vec![refs_sequence(input.schema_refs)]),
        record("dependencies", vec![refs_sequence(input.dependency_refs)]),
        record("dependents", vec![refs_sequence(input.dependent_refs)]),
        record("effects", vec![optional_ref_value(input.effect_manifest_ref)]),
        record("policy", vec![refs_sequence(input.policy_refs)]),
        record("evidence", vec![refs_sequence(input.evidence_refs)]),
        record("classifications", vec![strings_value(input.classifications)]),
        record("visibility", vec![
            string(input.visibility_decision),
            optional_ref_value(input.redaction_profile_ref),
        ]),
        checks_value(&passing(&[
            "full-ref-identity",
            "names-are-metadata",
            "visibility-filtered",
            "redaction-profile-bound",
        ])),
    ]))
}

fn validate_summary_input(input: &SummaryValueInput<'_>) -> Result<()> {
    validate_ref(input.artifact_ref, molten_preserves_core::view::FieldLabel("catalog artifact ref"))?;
    validate_non_empty(input.artifact_kind, molten_preserves_core::view::FieldLabel("catalog artifact kind"))?;
    validate_ref(input.payload_ref, molten_preserves_core::view::FieldLabel("catalog payload ref"))?;
    validate_refs(input.name_refs, "catalog name ref")?;
    validate_refs(input.schema_refs, "catalog schema ref")?;
    validate_refs(input.dependency_refs, "catalog dependency ref")?;
    validate_refs(input.dependent_refs, "catalog dependent ref")?;
    if let Some(effect_manifest_ref) = input.effect_manifest_ref {
        validate_ref(effect_manifest_ref, molten_preserves_core::view::FieldLabel("catalog effect ref"))?;
    }
    validate_refs(input.policy_refs, "catalog policy ref")?;
    validate_refs(input.evidence_refs, "catalog evidence ref")
}

/// Whether a rendered artifact view includes the underlying payload body.
#[octet::sealed_enum]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayloadVisibility {
    Included,
    Omitted,
}

/// Whether rendered artifact view content was redacted before display.
#[octet::sealed_enum]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedactionMode {
    Redacted,
    Raw,
}

/// The view of `summary` rendering `content` (the payload, the ledger value, or `<none>`).
pub fn view_value(
    summary: &Summary,
    content: &PackedValue,
    payload: PayloadVisibility,
    redaction: RedactionMode,
) -> PackedValue {
    let payload_atom = match payload {
        PayloadVisibility::Included => BooleanAtom::True,
        PayloadVisibility::Omitted => BooleanAtom::False,
    };
    let redaction_label = match redaction {
        RedactionMode::Redacted => "redacted",
        RedactionMode::Raw => "raw",
    };
    record("catalog-view-v1", vec![
        string(CATALOG_VIEW_SCHEMA),
        record("artifact", vec![string(&summary.artifact_ref), string(&summary.artifact_kind)]),
        record("summary", vec![summary.value.clone()]),
        record("content", vec![content.clone()]),
        record("render", vec![bool_value(payload_atom), string(redaction_label)]),
        record("classifications", vec![strings_value(&summary.classifications)]),
        checks_value(&passing(&["full-ref-identity", "redacted-before-render", "no-name-identity"])),
    ])
}

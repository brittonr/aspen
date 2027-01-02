//! Confidential field labels: which field of which surface carries secret material.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vault::grammar::*;
use crate::vault::lexicon::*;
use crate::vault::rules::*;

const CHECKS: [&str; 3] = ["field-label-metadata", "no-plaintext-default", "policy-bound"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfidentialLabelInput {
    pub surface: String,
    pub field_path: String,
    pub classification: String,
    pub schema_ref: String,
    pub policy_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfidentialLabel {
    pub label_ref: String,
    pub surface: String,
    pub field_path: String,
    pub classification: String,
    pub schema_ref: String,
    pub policy_refs: Vec<String>,
    pub value: PackedValue,
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn confidential_label_value(input: &ConfidentialLabelInput) -> Result<PackedValue> {
    validate_non_empty(&input.surface, molten_preserves_core::view::FieldLabel("confidential label surface"))?;
    validate_non_empty(&input.field_path, molten_preserves_core::view::FieldLabel("confidential label field path"))?;
    Vocabulary::Classification.validate(&input.classification)?;
    validate_ref(&input.schema_ref, molten_preserves_core::view::FieldLabel("confidential label schema ref"))?;
    validate_refs(&input.policy_refs, "confidential label policy ref")?;
    Ok(record("confidential-label-v1", vec![
        string(CONFIDENTIAL_LABEL_SCHEMA),
        record("surface", vec![string(&input.surface)]),
        record("field-path", vec![string(&input.field_path)]),
        record("classification", vec![string(&input.classification)]),
        record("schema", vec![string(&input.schema_ref)]),
        record("policy", vec![refs_sequence(&input.policy_refs)]),
        checks_value(&CHECKS.map(|name| (name, "pass"))),
    ]))
}

pub fn parse_confidential_label(value: &PackedValue) -> Result<ConfidentialLabel> {
    let fields = fields_of(value, "confidential-label-v1", 7)?;
    require_schema(
        &fields[0],
        CONFIDENTIAL_LABEL_SCHEMA,
        molten_preserves_core::view::FieldLabel("confidential label"),
    )?;
    let surface =
        read_string(&fields[1], "surface", molten_preserves_core::view::FieldLabel("confidential label surface"))?;
    let field_path = read_string(
        &fields[2],
        "field-path",
        molten_preserves_core::view::FieldLabel("confidential label field path"),
    )?;
    let classification = read_string(
        &fields[3],
        "classification",
        molten_preserves_core::view::FieldLabel("confidential label classification"),
    )?;
    Vocabulary::Classification.validate(&classification)?;
    let schema_ref =
        read_ref(&fields[4], "schema", molten_preserves_core::view::FieldLabel("confidential label schema ref"))?;
    let policy_refs =
        read_refs(&fields[5], "policy", molten_preserves_core::view::FieldLabel("confidential label policy refs"))?;
    require_checks(&fields[6], &CHECKS)?;
    debug_assert_eq!(fields.len(), 7);
    debug_assert!(!classification.is_empty());
    Ok(ConfidentialLabel {
        label_ref: canonical_hash(value),
        surface,
        field_path,
        classification,
        schema_ref,
        policy_refs,
        value: value.clone(),
    })
}

struct FixtureLabelSpec<'a> {
    surface: &'a str,
    field_path: &'a str,
    schema_ref: &'a str,
}

fn build_fixture_label(spec: FixtureLabelSpec<'_>, policy_refs: &[String]) -> Result<ConfidentialLabel> {
    let value = confidential_label_value(&ConfidentialLabelInput {
        surface: spec.surface.to_string(),
        field_path: spec.field_path.to_string(),
        classification: "secret".to_string(),
        schema_ref: spec.schema_ref.to_string(),
        policy_refs: policy_refs.to_vec(),
    })?;
    parse_confidential_label(&value)
}

/// The secret labels of the confidentiality fixture, one per surface that can carry a secret.
pub fn fixture_field_labels() -> Result<Vec<ConfidentialLabel>> {
    let schema = fixture_ref("field-label-schema");
    let policy = vec![fixture_ref("field-label-policy")];
    let surfaces = [
        ("envelope", "/payload"),
        ("trace", "/events/*/payload"),
        ("receipt", "/diagnostics"),
        ("snapshot", "/state/secret"),
        ("storage", "/value"),
        ("transcript", "/stanzas/*/output"),
        ("catalog", "/payload"),
        ("report", "/observations/*/value"),
        ("bundle", "/artifacts/report"),
    ];
    let mut labels = Vec::with_capacity(surfaces.len());
    for (surface, field_path) in surfaces {
        let label = build_fixture_label(
            FixtureLabelSpec {
                surface,
                field_path,
                schema_ref: &schema,
            },
            &policy,
        )?;
        molten_preserves_core::bounded::push(&mut labels, label, MAX_SECRET_MARKERS, "confidential labels")?;
    }
    debug_assert_eq!(labels.len(), surfaces.len());
    debug_assert!(!schema.is_empty());
    Ok(labels)
}

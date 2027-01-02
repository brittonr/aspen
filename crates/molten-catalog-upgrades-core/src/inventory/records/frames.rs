//! `catalog-query-v1`, `catalog-result-v1` and `catalog-receipt-v1` values.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::failure::*;
use crate::inventory::fields::*;
use crate::inventory::scope::*;
use crate::inventory::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const CATALOG: &str = "catalog";

/// What one catalog operation asked for.
#[derive(Debug, Clone, Copy)]
pub struct QueryValueInput<'a> {
    pub operation: &'a str,
    pub root_refs: &'a [String],
    pub include_dependencies: bool,
    pub include_dependents: bool,
    pub filters: &'a [Filter],
    pub visibility: &'a VisibilityInput,
    pub render_mode: &'a str,
    pub include_payload: bool,
}

pub(crate) struct ReceiptValueInput<'a> {
    pub operation: &'a str,
    pub decision: &'a str,
    pub query_ref: &'a str,
    pub result_ref: Option<&'a str>,
    pub refs: &'a [String],
    pub diagnostics: &'a [String],
    pub checks: &'a [(&'a str, &'a str)],
}

/// An operation on one resolved artifact, with the options its query records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum SubjectOperation {
    View { include_payload: bool, redacted: bool },
    Dependencies { transitive: bool },
    Dependents { transitive: bool },
    Impact { transitive: bool },
    Receipts,
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn query_value(input: &QueryValueInput<'_>) -> Result<PackedValue> {
    validate_non_empty(input.operation, molten_preserves_core::view::FieldLabel("catalog operation"))?;
    validate_refs(input.root_refs, "catalog query root ref")?;
    validate_filters(input.filters)?;
    validate_visibility(input.visibility)?;
    debug_assert!(!input.operation.is_empty());
    debug_assert!(!input.render_mode.is_empty());
    Ok(record("catalog-query-v1", vec![
        string(CATALOG_QUERY_SCHEMA),
        record("operation", vec![string(input.operation)]),
        record("scope", vec![
            refs_sequence(input.root_refs),
            bool_value(BooleanAtom::from(input.include_dependencies)),
            bool_value(BooleanAtom::from(input.include_dependents)),
        ]),
        record("filters", vec![sequence(input.filters.iter().map(Filter::value).collect())]),
        visibility_value(input.visibility),
        record("render", vec![
            string(input.render_mode),
            bool_value(BooleanAtom::from(input.include_payload)),
        ]),
        checks_value(&passing(&[
            "no-name-identity",
            "visibility-filtered",
            "bounded-query",
            "short-id-ui-only",
        ])),
    ]))
}

fn visibility_value(visibility: &VisibilityInput) -> PackedValue {
    record("visibility", vec![
        refs_sequence(&visibility.policy_refs),
        refs_sequence(&visibility.capability_refs),
        refs_sequence(&visibility.hidden_refs),
        optional_ref_value(visibility.redaction_profile_ref.as_deref()),
    ])
}

/// The query of `catalog list`, after its visibility and kind are validated.
pub fn list_query(input: &ListInput) -> Result<PackedValue> {
    validate_visibility(&input.visibility)?;
    if let Some(kind) = input.kind.as_deref() {
        validate_non_empty(kind, molten_preserves_core::view::FieldLabel("catalog list kind"))?;
    }
    let filters = input.kind.iter().map(|kind| Filter::ArtifactKind(kind.clone())).collect::<Vec<_>>();
    query_value(&QueryValueInput {
        operation: "list",
        root_refs: &[],
        include_dependencies: true,
        include_dependents: false,
        filters: &filters,
        visibility: &input.visibility,
        render_mode: "summary",
        include_payload: false,
    })
}

/// The query of `catalog search`, after its visibility, roots and filters are validated.
pub fn search_query(input: &SearchInput) -> Result<PackedValue> {
    validate_visibility(&input.visibility)?;
    validate_refs(&input.root_refs, "catalog search root ref")?;
    validate_filters(&input.filters)?;
    query_value(&QueryValueInput {
        operation: "search",
        root_refs: &input.root_refs,
        include_dependencies: input.include_dependencies,
        include_dependents: input.include_dependents,
        filters: &input.filters,
        visibility: &input.visibility,
        render_mode: "summary",
        include_payload: false,
    })
}

/// The query of an operation on the one artifact `full_ref`.
pub fn subject_query(operation: SubjectOperation, full_ref: &str, visibility: &VisibilityInput) -> Result<PackedValue> {
    let (name, include_dependencies, include_dependents, render_mode, include_payload) = match operation {
        SubjectOperation::View {
            include_payload,
            redacted,
        } => ("view", false, false, if redacted { "redacted" } else { "raw" }, include_payload),
        SubjectOperation::Dependencies { transitive } => ("deps", transitive, false, "summary", false),
        SubjectOperation::Dependents { transitive } => ("dependents", false, transitive, "summary", false),
        SubjectOperation::Impact { transitive } => ("impact", false, transitive, "impact-query", false),
        SubjectOperation::Receipts => ("receipts", false, false, "redacted-receipts", true),
    };
    let root_refs = [full_ref.to_string()];
    debug_assert!(!name.is_empty());
    debug_assert!(!render_mode.is_empty());
    query_value(&QueryValueInput {
        operation: name,
        root_refs: &root_refs,
        include_dependencies,
        include_dependents,
        filters: &[Filter::Ref(full_ref.to_string())],
        visibility,
        render_mode,
        include_payload,
    })
}

/// The query of the chunk-store status over the visible manifests.
pub fn chunk_store_query(manifest_refs: &[String], visibility: &VisibilityInput) -> Result<PackedValue> {
    query_value(&QueryValueInput {
        operation: "chunk-store",
        root_refs: manifest_refs,
        include_dependencies: false,
        include_dependents: false,
        filters: &[Filter::Text("chunk-store:".to_string())],
        visibility,
        render_mode: "chunk-store-status",
        include_payload: false,
    })
}

pub(crate) struct ResultHeader<'a> {
    pub(crate) query_ref: &'a str,
    pub(crate) decision: &'a str,
}

pub(crate) fn result_value(
    header: ResultHeader<'_>,
    items: &[PackedValue],
    diagnostics: &[String],
    checks: &[(&str, &str)],
) -> Result<PackedValue> {
    validate_ref(header.query_ref, molten_preserves_core::view::FieldLabel("catalog result query ref"))?;
    validate_decision(header.decision, molten_preserves_core::view::FieldLabel(CATALOG))?;
    Ok(record("catalog-result-v1", vec![
        string(CATALOG_RESULT_SCHEMA),
        record("query", vec![string(header.query_ref)]),
        record("decision", vec![string(header.decision)]),
        record("results", vec![sequence(items.to_vec())]),
        record("diagnostics", vec![strings_value(diagnostics)]),
        checks_value(checks),
    ]))
}

pub(crate) fn receipt_value(input: &ReceiptValueInput<'_>) -> Result<PackedValue> {
    validate_non_empty(input.operation, molten_preserves_core::view::FieldLabel("catalog receipt operation"))?;
    validate_decision(input.decision, molten_preserves_core::view::FieldLabel(CATALOG))?;
    validate_ref(input.query_ref, molten_preserves_core::view::FieldLabel("catalog receipt query ref"))?;
    if let Some(result_ref) = input.result_ref {
        validate_ref(result_ref, molten_preserves_core::view::FieldLabel("catalog receipt result ref"))?;
    }
    validate_refs(input.refs, "catalog receipt ref")?;
    let all_checks = with_leading_checks(&[("canonical-receipt", "pass")], input.checks, "catalog receipt checks")?;
    debug_assert!(!all_checks.is_empty());
    debug_assert!(!input.operation.is_empty());
    Ok(record("catalog-receipt-v1", vec![
        string(CATALOG_RECEIPT_SCHEMA),
        record("operation", vec![string(input.operation)]),
        record("decision", vec![string(input.decision)]),
        record("query", vec![string(input.query_ref)]),
        record("result", vec![optional_ref_value(input.result_ref)]),
        record("refs", vec![refs_sequence(&sorted_unique(input.refs))]),
        record("diagnostics", vec![strings_value(input.diagnostics)]),
        checks_value(&all_checks),
    ]))
}

/// `leading` followed by `checks`, at most [`MAX_CATALOG_CHECKS`] in all.
pub(crate) fn with_leading_checks<'a>(
    leading: &[(&'a str, &'a str)],
    checks: &[(&'a str, &'a str)],
    label: &str,
) -> Result<Vec<(&'a str, &'a str)>> {
    molten_preserves_core::bounded::ensure_count_at_most(checks.len(), MAX_CATALOG_CHECKS, label)?;
    let mut all_checks = Vec::new();
    molten_preserves_core::bounded::extend(&mut all_checks, leading, MAX_CATALOG_CHECKS, label)?;
    for check in checks {
        molten_preserves_core::bounded::push(&mut all_checks, *check, MAX_CATALOG_CHECKS, label)?;
    }
    Ok(all_checks)
}

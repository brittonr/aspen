//! The manifest of an exported candidate bundle.
//!
//! A bundle names the explanation it was exported from, repeats its object, filters, and GC
//! evidence lists, and lists the artifacts the shell copied into `artifacts/<dir>/`. It is not
//! authority: admission, plan, apply, execute, and remote clearance import are still required.
//! The `<object ..>` and `<filters ..>` fields it shares with explanations and verifications are
//! written by `scope_fields` and read by `parse_scope`.

use molten_preserves_core::model::*;

use crate::codec::reader::*;
use crate::codec::shapes::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::review::survey::*;

/// The artifact groups a bundle carries under `artifacts/`, in export order.
pub const ARTIFACT_DIRS: [&str; 6] = [
    "gc-plans",
    "gc-applies",
    "gc-executes",
    "gc-audits",
    "receipts",
    "tombstones",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateBundle {
    pub bundle_ref: String,
    pub explain_ref: String,
    pub object_ref: String,
    pub object_kind: Option<String>,
    pub retention_class: Option<String>,
    pub action: Option<String>,
    pub subsystem: Option<String>,
    pub gc_plan_refs: Vec<String>,
    pub gc_apply_refs: Vec<String>,
    pub gc_execution_refs: Vec<String>,
    pub gc_audit_refs: Vec<String>,
    pub retention_receipt_refs: Vec<String>,
    pub tombstone_refs: Vec<String>,
    pub artifact_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

impl CandidateBundle {
    /// The object and filters of the explanation this bundle was exported from.
    pub fn filters(&self) -> CandidateExplainInput<'_> {
        CandidateExplainInput {
            object_ref: &self.object_ref,
            object_kind: self.object_kind.as_deref(),
            retention_class: self.retention_class.as_deref(),
            action: self.action.as_deref(),
            subsystem: self.subsystem.as_deref(),
        }
    }
}

/// The labels and messages one artifact's object and filter readers use.
pub(crate) struct ScopeLabels {
    pub(crate) object: &'static str,
    pub(crate) object_ref: &'static str,
    pub(crate) object_kind: &'static str,
    pub(crate) filters: &'static str,
    pub(crate) subsystem: &'static str,
}

/// The object and filters read back from an explanation, bundle, or verification.
pub(crate) struct ParsedScope {
    pub(crate) object_ref: String,
    pub(crate) object_kind: Option<String>,
    pub(crate) retention_class: Option<String>,
    pub(crate) action: Option<String>,
    pub(crate) subsystem: Option<String>,
}

const BUNDLE_LABELS: ScopeLabels = ScopeLabels {
    object: "expected retention candidate bundle object",
    object_ref: "retention bundle object ref",
    object_kind: "retention bundle object kind",
    filters: "expected retention bundle filters",
    subsystem: "retention bundle subsystem",
};

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// The bundle manifest for `explain` with the artifacts the shell exported and the
/// `retention-bundle-missing-artifact:` diagnostics of those it could not read.
pub fn candidate_bundle(
    explain: &CandidateExplain,
    artifact_refs: &[String],
    diagnostics: &[String],
) -> crate::failure::Result<CandidateBundle> {
    validate_bundle_parts(explain, artifact_refs, diagnostics)?;
    let (object, filters) = scope_fields(&explain.filters());
    let value = molten_preserves_core::build::record("retention-candidate-bundle-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RETENTION_CANDIDATE_BUNDLE_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("explain"), &explain.explain_ref),
        object,
        filters,
        tagged_texts("gc-plans", &explain.gc_plan_refs),
        tagged_texts("gc-applies", &explain.gc_apply_refs),
        tagged_texts("gc-executes", &explain.gc_execution_refs),
        tagged_texts("gc-audits", &explain.gc_audit_refs),
        tagged_texts("retention-receipts", &explain.retention_receipt_refs),
        tagged_texts("tombstones", &explain.tombstone_refs),
        tagged_texts("artifacts", artifact_refs),
        tagged_texts("diagnostics", diagnostics),
        checks_value(&[
            ("bundle-is-not-authority", "pass"),
            ("read-only-export", "pass"),
            ("normal-admission-still-required", "pass"),
            ("plan-apply-execute-still-required", "pass"),
            ("remote-clearance-import-still-required", "pass"),
        ]),
    ]);
    debug_assert!(!explain.explain_ref.is_empty());
    debug_assert!(!explain.object_ref.is_empty());
    parse_candidate_bundle(&value)
}

fn validate_bundle_parts(
    explain: &CandidateExplain,
    artifact_refs: &[String],
    diagnostics: &[String],
) -> crate::failure::Result<()> {
    crate::guard::require_ref(
        &explain.explain_ref,
        molten_preserves_core::view::FieldLabel("retention bundle explain ref"),
    )?;
    validate_explain_parts(&explain.filters(), &explain.lists(), &explain.diagnostics)?;
    crate::guard::validate_refs(artifact_refs, "retention bundle artifact ref")?;
    crate::guard::validate_diagnostics(diagnostics, "retention bundle diagnostics")
}

pub fn parse_candidate_bundle(value: &PackedValue) -> crate::failure::Result<CandidateBundle> {
    let message = "expected <retention-candidate-bundle-v1 ...>";
    let [
        schema,
        explain,
        object,
        filters,
        plans,
        applies,
        executes,
        audits,
        receipts,
        tombstones,
        artifacts,
        diagnostics,
        checks,
    ] = expect_fields(value, molten_preserves_core::view::FieldLabel("retention-candidate-bundle-v1"), 13, message)?
    else {
        return Err(crate::failure::KernelError::invalid_harness(message));
    };
    let schema_id = molten_preserves_core::schema::RETENTION_CANDIDATE_BUNDLE_SCHEMA;
    require_schema(schema, schema_id, molten_preserves_core::view::FieldLabel("retention candidate bundle schema"))?;
    let explain_ref = record_ref(explain, "explain")?;
    let scope = parse_scope(object, filters, &BUNDLE_LABELS)?;
    let gc_plan_refs = record_ref_sequence(plans, "gc-plans")?;
    let gc_apply_refs = record_ref_sequence(applies, "gc-applies")?;
    let gc_execution_refs = record_ref_sequence(executes, "gc-executes")?;
    let gc_audit_refs = record_ref_sequence(audits, "gc-audits")?;
    let retention_receipt_refs = record_ref_sequence(receipts, "retention-receipts")?;
    let tombstone_refs = record_ref_sequence(tombstones, "tombstones")?;
    let artifact_refs = record_ref_sequence(artifacts, "artifacts")?;
    let diagnostics = record_string_sequence(diagnostics, "diagnostics")?;
    let checks = parse_checks(checks)?;
    for name in [
        "bundle-is-not-authority",
        "read-only-export",
        "normal-admission-still-required",
        "plan-apply-execute-still-required",
        "remote-clearance-import-still-required",
    ] {
        require_check(&checks, name, molten_preserves_core::view::FieldLabel("retention candidate bundle"))?;
    }
    debug_assert!(!explain_ref.is_empty());
    debug_assert!(!scope.object_ref.is_empty());
    Ok(CandidateBundle {
        bundle_ref: molten_preserves_core::build::canonical_hash(value),
        explain_ref,
        object_ref: scope.object_ref,
        object_kind: scope.object_kind,
        retention_class: scope.retention_class,
        action: scope.action,
        subsystem: scope.subsystem,
        gc_plan_refs,
        gc_apply_refs,
        gc_execution_refs,
        gc_audit_refs,
        retention_receipt_refs,
        tombstone_refs,
        artifact_refs,
        diagnostics,
        value: value.clone(),
    })
}

/// Every GC evidence reference the bundle's lists name, in [`ARTIFACT_DIRS`] order, duplicates
/// kept.
pub fn expected_refs(bundle: &CandidateBundle) -> crate::failure::Result<Vec<String>> {
    let groups = [
        &bundle.gc_plan_refs,
        &bundle.gc_apply_refs,
        &bundle.gc_execution_refs,
        &bundle.gc_audit_refs,
        &bundle.retention_receipt_refs,
        &bundle.tombstone_refs,
    ];
    let mut refs = Vec::new();
    for reference in groups.into_iter().flatten() {
        crate::guard::push_bounded(
            &mut refs,
            reference.clone(),
            crate::vocab::MAX_REFS,
            "retention bundle expected refs",
        )?;
    }
    debug_assert_eq!(groups.len(), ARTIFACT_DIRS.len());
    debug_assert!(u64::try_from(refs.len()).is_ok_and(|n| n <= crate::vocab::MAX_REFS));
    Ok(refs)
}

/// `<object "blake3:..." <none>|<some kind>>` and `<filters <class ..> <action ..> <subsystem
/// ..>>`.
pub(crate) fn scope_fields(scope: &CandidateExplainInput<'_>) -> (PackedValue, PackedValue) {
    let object = molten_preserves_core::build::record("object", vec![
        molten_preserves_core::build::string(scope.object_ref),
        optional_string_value(scope.object_kind),
    ]);
    let filters = molten_preserves_core::build::record("filters", vec![
        tagged("class", optional_string_value(scope.retention_class)),
        tagged("action", optional_string_value(scope.action)),
        tagged("subsystem", optional_string_value(scope.subsystem)),
    ]);
    (object, filters)
}

/// Reads the fields [`scope_fields`] writes, with the artifact's own messages.
pub(crate) fn parse_scope(
    object: &PackedValue,
    filters: &PackedValue,
    labels: &ScopeLabels,
) -> crate::failure::Result<ParsedScope> {
    let [reference, kind] = expect_fields(object, molten_preserves_core::view::FieldLabel("object"), 2, labels.object)?
    else {
        return Err(crate::failure::KernelError::invalid_harness(labels.object));
    };
    let object_ref = required_string(reference, labels.object_ref)?;
    crate::guard::require_ref(&object_ref, molten_preserves_core::view::FieldLabel(labels.object_ref))?;
    let object_kind = optional_record_string(kind, labels.object_kind)?;
    object_kind.as_deref().map_or(Ok(()), |kind| {
        crate::guard::validate_name(kind, molten_preserves_core::view::FieldLabel(labels.object_kind))
    })?;
    let [class, action, subsystem] =
        expect_fields(filters, molten_preserves_core::view::FieldLabel("filters"), 3, labels.filters)?
    else {
        return Err(crate::failure::KernelError::invalid_harness(labels.filters));
    };
    let retention_class = record_optional_string(class, "class")?;
    retention_class.as_deref().map_or(Ok(()), crate::vocab::validate_class)?;
    let action = record_optional_string(action, "action")?;
    action.as_deref().map_or(Ok(()), crate::vocab::validate_action)?;
    let subsystem = record_optional_string(subsystem, "subsystem")?;
    subsystem.as_deref().map_or(Ok(()), |subsystem| {
        crate::guard::validate_name(subsystem, molten_preserves_core::view::FieldLabel(labels.subsystem))
    })?;
    debug_assert!(!object_ref.is_empty());
    debug_assert!(object_ref.starts_with("blake3:"));
    Ok(ParsedScope {
        object_ref,
        object_kind,
        retention_class,
        action,
        subsystem,
    })
}

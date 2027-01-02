//! Read-only discovery of the evidence already recorded for one GC candidate.
//!
//! An explanation lists the stored pins, admissions, remote clearances and their imports, GC
//! plans, applies, executions, audits, receipts, and tombstones that speak about the candidate
//! object under its optional filters. It is catalog discovery only: admission, plan, apply,
//! execute, and remote clearance import are still required before anything is collected.

use molten_preserves_core::model::*;

use crate::codec::reader::*;
use crate::codec::shapes::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::review::manifest::*;

/// The candidate object and the optional filters its evidence is narrowed by.
#[derive(Debug, Clone, Copy)]
pub struct CandidateExplainInput<'a> {
    pub object_ref: &'a str,
    pub object_kind: Option<&'a str>,
    pub retention_class: Option<&'a str>,
    pub action: Option<&'a str>,
    pub subsystem: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateExplain {
    pub explain_ref: String,
    pub object_ref: String,
    pub object_kind: Option<String>,
    pub retention_class: Option<String>,
    pub action: Option<String>,
    pub subsystem: Option<String>,
    pub pin_refs: Vec<String>,
    pub admission_refs: Vec<String>,
    pub remote_clearance_refs: Vec<String>,
    pub remote_clearance_import_refs: Vec<String>,
    pub gc_plan_refs: Vec<String>,
    pub gc_apply_refs: Vec<String>,
    pub gc_execution_refs: Vec<String>,
    pub gc_audit_refs: Vec<String>,
    pub retention_receipt_refs: Vec<String>,
    pub tombstone_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

impl CandidateExplain {
    /// The object and filters this explanation was made for.
    pub fn filters(&self) -> CandidateExplainInput<'_> {
        CandidateExplainInput {
            object_ref: &self.object_ref,
            object_kind: self.object_kind.as_deref(),
            retention_class: self.retention_class.as_deref(),
            action: self.action.as_deref(),
            subsystem: self.subsystem.as_deref(),
        }
    }

    pub(crate) fn lists(&self) -> EvidenceLists<'_> {
        EvidenceLists {
            pins: &self.pin_refs,
            admissions: &self.admission_refs,
            remote_clearances: &self.remote_clearance_refs,
            remote_clearance_imports: &self.remote_clearance_import_refs,
            gc_plans: &self.gc_plan_refs,
            gc_applies: &self.gc_apply_refs,
            gc_executes: &self.gc_execution_refs,
            gc_audits: &self.gc_audit_refs,
            receipts: &self.retention_receipt_refs,
            tombstones: &self.tombstone_refs,
        }
    }
}

/// The evidence reference lists of one explanation, in artifact order.
#[derive(Clone, Copy)]
pub(crate) struct EvidenceLists<'a> {
    pub(crate) pins: &'a [String],
    pub(crate) admissions: &'a [String],
    pub(crate) remote_clearances: &'a [String],
    pub(crate) remote_clearance_imports: &'a [String],
    pub(crate) gc_plans: &'a [String],
    pub(crate) gc_applies: &'a [String],
    pub(crate) gc_executes: &'a [String],
    pub(crate) gc_audits: &'a [String],
    pub(crate) receipts: &'a [String],
    pub(crate) tombstones: &'a [String],
}

const EXPLAIN_LABELS: ScopeLabels = ScopeLabels {
    object: "expected retention candidate object",
    object_ref: "retention candidate object ref",
    object_kind: "retention candidate object kind",
    filters: "expected retention candidate filters",
    subsystem: "retention candidate subsystem",
};

const NOTES_LABEL: &str = "retention candidate explain diagnostics";

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// Lists the stored evidence about one candidate (old `explain_candidate_with_root`).
pub fn explain_candidate<S: crate::port::Store + ?Sized>(
    store: &S,
    input: &CandidateExplainInput<'_>,
) -> crate::failure::Result<CandidateExplain, crate::failure::PortError<S::Error>> {
    validate_filters(input)?;
    let found = crate::review::canvass::MatchRefs::collect(store, input)?;
    let lists = found.lists();
    let diagnostics = explain_notes(&lists)?;
    let value = explain_value(input, &lists, &diagnostics)?;
    Ok(parse_candidate_explain(&value)?)
}

fn explain_notes(lists: &EvidenceLists<'_>) -> crate::failure::Result<Vec<String>> {
    let groups = [
        lists.pins,
        lists.admissions,
        lists.remote_clearances,
        lists.remote_clearance_imports,
        lists.gc_plans,
        lists.gc_applies,
        lists.gc_executes,
        lists.gc_audits,
        lists.receipts,
        lists.tombstones,
    ];
    let mut diagnostics = Vec::new();
    if groups.iter().all(|refs| refs.is_empty()) {
        crate::guard::push_note(&mut diagnostics, "retention-candidate-no-known-evidence", NOTES_LABEL)?;
    }
    if !lists.pins.is_empty() {
        crate::guard::push_note(&mut diagnostics, "active-pins-present", NOTES_LABEL)?;
    }
    diagnostics.sort();
    diagnostics.dedup();
    debug_assert_eq!(groups.len(), 10);
    debug_assert!(lists.pins.is_empty() || diagnostics.iter().any(|d| d == "active-pins-present"));
    Ok(diagnostics)
}

fn explain_value(
    scope: &CandidateExplainInput<'_>,
    lists: &EvidenceLists<'_>,
    diagnostics: &[String],
) -> crate::failure::Result<PackedValue> {
    validate_explain_parts(scope, lists, diagnostics)?;
    let (object, filters) = scope_fields(scope);
    debug_assert!(!scope.object_ref.is_empty());
    debug_assert!(scope.object_ref.starts_with("blake3:"));
    Ok(molten_preserves_core::build::record("retention-candidate-explain-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RETENTION_CANDIDATE_EXPLAIN_SCHEMA),
        object,
        filters,
        tagged_texts("pins", lists.pins),
        tagged_texts("admissions", lists.admissions),
        tagged_texts("remote-clearances", lists.remote_clearances),
        tagged_texts("remote-clearance-imports", lists.remote_clearance_imports),
        tagged_texts("gc-plans", lists.gc_plans),
        tagged_texts("gc-applies", lists.gc_applies),
        tagged_texts("gc-executes", lists.gc_executes),
        tagged_texts("gc-audits", lists.gc_audits),
        tagged_texts("retention-receipts", lists.receipts),
        tagged_texts("tombstones", lists.tombstones),
        tagged_texts("diagnostics", diagnostics),
        checks_value(&[
            ("read-only-explain", "pass"),
            ("catalog-discovery-only", "pass"),
            ("normal-admission-still-required", "pass"),
            ("plan-apply-execute-still-required", "pass"),
            ("remote-clearance-import-still-required", "pass"),
        ]),
    ]))
}

pub fn parse_candidate_explain(value: &PackedValue) -> crate::failure::Result<CandidateExplain> {
    let message = "expected <retention-candidate-explain-v1 ...>";
    let [
        schema,
        object,
        filters,
        pins,
        admissions,
        clearances,
        imports,
        plans,
        applies,
        executes,
        audits,
        receipts,
        tombstones,
        diagnostics,
        checks,
    ] = expect_fields(value, molten_preserves_core::view::FieldLabel("retention-candidate-explain-v1"), 15, message)?
    else {
        return Err(crate::failure::KernelError::invalid_harness(message));
    };
    let schema_id = molten_preserves_core::schema::RETENTION_CANDIDATE_EXPLAIN_SCHEMA;
    require_schema(schema, schema_id, molten_preserves_core::view::FieldLabel("retention candidate explain schema"))?;
    let scope = parse_scope(object, filters, &EXPLAIN_LABELS)?;
    let pin_refs = record_ref_sequence(pins, "pins")?;
    let admission_refs = record_ref_sequence(admissions, "admissions")?;
    let remote_clearance_refs = record_ref_sequence(clearances, "remote-clearances")?;
    let remote_clearance_import_refs = record_ref_sequence(imports, "remote-clearance-imports")?;
    let gc_plan_refs = record_ref_sequence(plans, "gc-plans")?;
    let gc_apply_refs = record_ref_sequence(applies, "gc-applies")?;
    let gc_execution_refs = record_ref_sequence(executes, "gc-executes")?;
    let gc_audit_refs = record_ref_sequence(audits, "gc-audits")?;
    let retention_receipt_refs = record_ref_sequence(receipts, "retention-receipts")?;
    let tombstone_refs = record_ref_sequence(tombstones, "tombstones")?;
    let diagnostics = record_string_sequence(diagnostics, "diagnostics")?;
    let checks = parse_checks(checks)?;
    for name in [
        "read-only-explain",
        "normal-admission-still-required",
        "plan-apply-execute-still-required",
        "remote-clearance-import-still-required",
    ] {
        require_check(&checks, name, molten_preserves_core::view::FieldLabel("retention candidate explain"))?;
    }
    debug_assert!(!scope.object_ref.is_empty());
    debug_assert!(!checks.is_empty());
    Ok(CandidateExplain {
        explain_ref: molten_preserves_core::build::canonical_hash(value),
        object_ref: scope.object_ref,
        object_kind: scope.object_kind,
        retention_class: scope.retention_class,
        action: scope.action,
        subsystem: scope.subsystem,
        pin_refs,
        admission_refs,
        remote_clearance_refs,
        remote_clearance_import_refs,
        gc_plan_refs,
        gc_apply_refs,
        gc_execution_refs,
        gc_audit_refs,
        retention_receipt_refs,
        tombstone_refs,
        diagnostics,
        value: value.clone(),
    })
}

fn validate_filters(input: &CandidateExplainInput<'_>) -> crate::failure::Result<()> {
    crate::guard::require_ref(
        input.object_ref,
        molten_preserves_core::view::FieldLabel("retention candidate object ref"),
    )?;
    let kind_label = molten_preserves_core::view::FieldLabel("retention candidate object kind");
    input.object_kind.map_or(Ok(()), |kind| crate::guard::validate_name(kind, kind_label))?;
    input.retention_class.map_or(Ok(()), crate::vocab::validate_class)?;
    input.action.map_or(Ok(()), crate::vocab::validate_action)?;
    let subsystem_label = molten_preserves_core::view::FieldLabel("retention candidate subsystem");
    input.subsystem.map_or(Ok(()), |subsystem| crate::guard::validate_name(subsystem, subsystem_label))
}

/// The explanation value guards (old `validate_candidate_explain_value_input`).
pub(crate) fn validate_explain_parts(
    scope: &CandidateExplainInput<'_>,
    lists: &EvidenceLists<'_>,
    diagnostics: &[String],
) -> crate::failure::Result<()> {
    validate_filters(scope)?;
    crate::guard::validate_refs(lists.pins, "retention candidate pin ref")?;
    crate::guard::validate_refs(lists.admissions, "retention candidate admission ref")?;
    crate::guard::validate_refs(lists.remote_clearances, "retention candidate remote clearance ref")?;
    crate::guard::validate_refs(lists.remote_clearance_imports, "retention candidate remote clearance import ref")?;
    crate::guard::validate_refs(lists.gc_plans, "retention candidate GC plan ref")?;
    crate::guard::validate_refs(lists.gc_applies, "retention candidate GC apply ref")?;
    crate::guard::validate_refs(lists.gc_executes, "retention candidate GC execution ref")?;
    crate::guard::validate_refs(lists.gc_audits, "retention candidate GC audit ref")?;
    crate::guard::validate_refs(lists.receipts, "retention candidate receipt ref")?;
    crate::guard::validate_refs(lists.tombstones, "retention candidate tombstone ref")?;
    crate::guard::validate_diagnostics(diagnostics, NOTES_LABEL)
}

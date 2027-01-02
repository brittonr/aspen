//! Verification of an exported candidate bundle.
//!
//! The shell reads the bundle directory, runs these pure checks in the old order (scope, expected
//! references, artifact files, artifact groups, file references), sorts and deduplicates the
//! diagnostics, and records the outcome with [`candidate_bundle_verify`].

use molten_preserves_core::model::*;

use crate::codec::reader::*;
use crate::codec::shapes::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::review::manifest::*;
use crate::review::survey::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateBundleVerify {
    pub verify_ref: String,
    pub decision: String,
    pub bundle_ref: String,
    pub explain_ref: String,
    pub object_ref: String,
    pub object_kind: Option<String>,
    pub retention_class: Option<String>,
    pub action: Option<String>,
    pub subsystem: Option<String>,
    pub artifact_refs: Vec<String>,
    pub file_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

const NOTES_LABEL: &str = "retention bundle verify diagnostics";

const VERIFY_LABELS: ScopeLabels = ScopeLabels {
    object: "expected retention bundle verify object",
    object_ref: "retention bundle verify object ref",
    object_kind: "retention bundle verify object kind",
    filters: "expected retention bundle verify filters",
    subsystem: "retention bundle verify subsystem",
};

/// One `retention-bundle-*-mismatch` note per field where the bundle and its explanation differ.
pub fn bundle_scope_diagnostics(
    bundle: &CandidateBundle,
    explain: &CandidateExplain,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> crate::failure::Result<()> {
    let checks = [
        (bundle.explain_ref == explain.explain_ref, "retention-bundle-explain-ref-mismatch"),
        (bundle.object_ref == explain.object_ref, "retention-bundle-object-mismatch"),
        (bundle.object_kind == explain.object_kind, "retention-bundle-kind-mismatch"),
        (bundle.retention_class == explain.retention_class, "retention-bundle-class-mismatch"),
        (bundle.action == explain.action, "retention-bundle-action-mismatch"),
        (bundle.subsystem == explain.subsystem, "retention-bundle-subsystem-mismatch"),
        (bundle.gc_plan_refs == explain.gc_plan_refs, "retention-bundle-plan-refs-mismatch"),
        (bundle.gc_apply_refs == explain.gc_apply_refs, "retention-bundle-apply-refs-mismatch"),
        (bundle.gc_execution_refs == explain.gc_execution_refs, "retention-bundle-execute-refs-mismatch"),
        (bundle.gc_audit_refs == explain.gc_audit_refs, "retention-bundle-audit-refs-mismatch"),
        (
            bundle.retention_receipt_refs == explain.retention_receipt_refs,
            "retention-bundle-receipt-refs-mismatch",
        ),
        (bundle.tombstone_refs == explain.tombstone_refs, "retention-bundle-tombstone-refs-mismatch"),
    ];
    for (_, note) in checks.into_iter().filter(|(is_same, _)| !is_same) {
        crate::guard::push_note(diagnostics, note, NOTES_LABEL)?;
    }
    debug_assert!(!bundle.bundle_ref.is_empty());
    debug_assert!(!explain.explain_ref.is_empty());
    Ok(())
}

/// Duplicate manifest and expected references, expected references the manifest misses, and
/// manifest references nothing expects; returns the expected reference set the file scan checks.
pub fn expected_ref_notes(
    bundle: &CandidateBundle,
    expected_refs: &[String],
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> crate::failure::Result<alloc::collections::BTreeSet<String>> {
    duplicate_ref_diagnostics(&bundle.artifact_refs, "retention-bundle-duplicate-manifest-ref", diagnostics)?;
    duplicate_ref_diagnostics(expected_refs, "retention-bundle-duplicate-expected-ref", diagnostics)?;
    let manifest_refs = bundle.artifact_refs.iter().collect::<alloc::collections::BTreeSet<_>>();
    let expected_ref_set = expected_refs.iter().cloned().collect::<alloc::collections::BTreeSet<_>>();
    for reference in expected_refs.iter().filter(|reference| !manifest_refs.contains(reference)) {
        crate::guard::push_note(
            diagnostics,
            format!("retention-bundle-manifest-missing-ref:{reference}"),
            NOTES_LABEL,
        )?;
    }
    for reference in bundle.artifact_refs.iter().filter(|reference| !expected_ref_set.contains(*reference)) {
        let note = format!("retention-bundle-manifest-unreferenced-ref:{reference}");
        crate::guard::push_note(diagnostics, note, NOTES_LABEL)?;
    }
    Ok(expected_ref_set)
}

/// Manifest references with no artifact file, and artifact files the manifest does not list.
pub fn file_ref_notes(
    bundle: &CandidateBundle,
    file_refs: &[String],
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> crate::failure::Result<()> {
    let file_ref_set = file_refs.iter().collect::<alloc::collections::BTreeSet<_>>();
    let manifest_refs = bundle.artifact_refs.iter().collect::<alloc::collections::BTreeSet<_>>();
    for reference in bundle.artifact_refs.iter().filter(|reference| !file_ref_set.contains(reference)) {
        crate::guard::push_note(
            diagnostics,
            format!("retention-bundle-listed-ref-missing-file:{reference}"),
            NOTES_LABEL,
        )?;
    }
    for reference in file_refs.iter().filter(|reference| !manifest_refs.contains(reference)) {
        crate::guard::push_note(diagnostics, format!("retention-bundle-unlisted-file-ref:{reference}"), NOTES_LABEL)?;
    }
    Ok(())
}

/// One `{prefix}:{ref}` note per reference that occurs more than once, in reference order.
pub fn duplicate_ref_diagnostics(
    refs: &[String],
    prefix: &str,
    diagnostics: &mut impl molten_preserves_core::bounded::VecSink<String>,
) -> crate::failure::Result<()> {
    let mut seen = alloc::collections::BTreeSet::new();
    let mut duplicates = alloc::collections::BTreeSet::new();
    for reference in refs {
        if !seen.insert(reference) {
            duplicates.insert(reference);
        }
    }
    for reference in duplicates {
        crate::guard::push_note(diagnostics, format!("{prefix}:{reference}"), NOTES_LABEL)?;
    }
    Ok(())
}

/// Whether `value` parses as the artifact kind stored under `artifacts/<dir_name>/`.
pub fn artifact_kind_matches(dir_name: &str, value: &PackedValue) -> bool {
    match dir_name {
        "gc-plans" => crate::sweep::draft::parse_gc_plan(value).is_ok(),
        "gc-applies" => crate::sweep::commit::parse_gc_apply(value).is_ok(),
        "gc-executes" => crate::sweep::launch::parse_gc_execution_gate(value).is_ok(),
        "gc-audits" => crate::sweep::trail::parse_gc_audit(value).is_ok(),
        "receipts" => crate::holds::verdict::parse_receipt(value).is_ok(),
        "tombstones" => crate::holds::verdict::parse_tombstone(value).is_ok(),
        _ => false,
    }
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// The verification record of `bundle` with the shell's sorted file references and diagnostics.
pub fn candidate_bundle_verify(
    bundle: &CandidateBundle,
    decision: &str,
    file_refs: &[String],
    diagnostics: &[String],
) -> crate::failure::Result<CandidateBundleVerify> {
    crate::vocab::validate_decision(decision)?;
    crate::guard::require_ref(
        &bundle.bundle_ref,
        molten_preserves_core::view::FieldLabel("retention bundle verify bundle ref"),
    )?;
    crate::guard::require_ref(
        &bundle.explain_ref,
        molten_preserves_core::view::FieldLabel("retention bundle verify explain ref"),
    )?;
    crate::guard::validate_refs(&bundle.artifact_refs, "retention bundle verify artifact ref")?;
    crate::guard::validate_refs(file_refs, "retention bundle verify file ref")?;
    crate::guard::validate_diagnostics(diagnostics, NOTES_LABEL)?;
    let (object, filters) = scope_fields(&bundle.filters());
    let value = molten_preserves_core::build::record("retention-candidate-bundle-verify-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RETENTION_CANDIDATE_BUNDLE_VERIFY_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), decision),
        tagged_text(molten_preserves_core::view::FieldLabel("bundle"), &bundle.bundle_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("explain"), &bundle.explain_ref),
        object,
        filters,
        tagged_texts("artifacts", &bundle.artifact_refs),
        tagged_texts("files", file_refs),
        tagged_texts("diagnostics", diagnostics),
        checks_value(&[
            ("verify-is-not-authority", "pass"),
            ("read-only-verify", "pass"),
            ("normal-admission-still-required", "pass"),
            ("plan-apply-execute-still-required", "pass"),
            ("remote-clearance-import-still-required", "pass"),
        ]),
    ]);
    debug_assert!(!bundle.bundle_ref.is_empty());
    debug_assert!(!bundle.explain_ref.is_empty());
    parse_candidate_bundle_verify(&value)
}

pub fn parse_candidate_bundle_verify(value: &PackedValue) -> crate::failure::Result<CandidateBundleVerify> {
    let message = "expected <retention-candidate-bundle-verify-v1 ...>";
    let [
        schema,
        decision,
        bundle,
        explain,
        object,
        filters,
        artifacts,
        files,
        diagnostics,
        checks,
    ] = expect_fields(
        value,
        molten_preserves_core::view::FieldLabel("retention-candidate-bundle-verify-v1"),
        10,
        message,
    )?
    else {
        return Err(crate::failure::KernelError::invalid_harness(message));
    };
    let schema_id = molten_preserves_core::schema::RETENTION_CANDIDATE_BUNDLE_VERIFY_SCHEMA;
    require_schema(
        schema,
        schema_id,
        molten_preserves_core::view::FieldLabel("retention candidate bundle verify schema"),
    )?;
    let decision = record_string(decision, "decision")?;
    crate::vocab::validate_decision(&decision)?;
    let bundle_ref = record_ref(bundle, "bundle")?;
    let explain_ref = record_ref(explain, "explain")?;
    let scope = parse_scope(object, filters, &VERIFY_LABELS)?;
    let artifact_refs = record_ref_sequence(artifacts, "artifacts")?;
    let file_refs = record_ref_sequence(files, "files")?;
    let diagnostics = record_string_sequence(diagnostics, "diagnostics")?;
    let checks = parse_checks(checks)?;
    for name in [
        "verify-is-not-authority",
        "read-only-verify",
        "normal-admission-still-required",
        "plan-apply-execute-still-required",
        "remote-clearance-import-still-required",
    ] {
        require_check(&checks, name, molten_preserves_core::view::FieldLabel("retention candidate bundle verify"))?;
    }
    debug_assert!(!bundle_ref.is_empty());
    debug_assert!(!explain_ref.is_empty());
    Ok(CandidateBundleVerify {
        verify_ref: molten_preserves_core::build::canonical_hash(value),
        decision,
        bundle_ref,
        explain_ref,
        object_ref: scope.object_ref,
        object_kind: scope.object_kind,
        retention_class: scope.retention_class,
        action: scope.action,
        subsystem: scope.subsystem,
        artifact_refs,
        file_refs,
        diagnostics,
        value: value.clone(),
    })
}

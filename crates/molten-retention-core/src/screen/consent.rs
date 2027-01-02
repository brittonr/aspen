//! Typed evidence admissions: one scoped, current, unrevoked statement that a policy, authority,
//! supporting evidence, reference index, or remote GC plan applies to an object and action.

use molten_preserves_core::model::*;

use crate::codec::reader::*;
use crate::codec::shapes::*;
use crate::guard::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vocab::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceAdmissionInput<'a> {
    pub kind: &'a str,
    pub decision: &'a str,
    pub requester_ref: &'a str,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub action: &'a str,
    pub bound_refs: &'a [String],
    pub retained_refs: &'a [String],
    pub remote_refs: &'a [String],
    pub is_reference_index_complete: bool,
    pub is_current: bool,
    pub revoked_refs: &'a [String],
    pub diagnostics: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceAdmission {
    pub admission_ref: String,
    pub kind: String,
    pub decision: String,
    pub requester_ref: String,
    pub object_ref: String,
    pub object_kind: String,
    pub retention_class: String,
    pub action: String,
    pub bound_refs: Vec<String>,
    pub retained_refs: Vec<String>,
    pub remote_refs: Vec<String>,
    pub is_reference_index_complete: bool,
    pub is_current: bool,
    pub revoked_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn evidence_admission_value(input: &EvidenceAdmissionInput<'_>) -> crate::failure::Result<PackedValue> {
    validate_admission_input(input)?;
    debug_assert!(!input.object_ref.is_empty());
    debug_assert!(!input.requester_ref.is_empty());
    Ok(molten_preserves_core::build::record("retention-evidence-admission-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RETENTION_EVIDENCE_ADMISSION_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("kind"), input.kind),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), input.decision),
        tagged_text(molten_preserves_core::view::FieldLabel("requester"), input.requester_ref),
        object_value(crate::codec::shapes::ObjectIdentity {
            object_ref: input.object_ref,
            object_kind: input.object_kind,
        }),
        tagged_text(molten_preserves_core::view::FieldLabel("class"), input.retention_class),
        tagged_text(molten_preserves_core::view::FieldLabel("action"), input.action),
        tagged_texts("bound", input.bound_refs),
        tagged_texts("retained", input.retained_refs),
        tagged_texts("remote", input.remote_refs),
        tagged_text(
            molten_preserves_core::view::FieldLabel("reference-index-complete"),
            pass_or_deny(input.is_reference_index_complete),
        ),
        tagged_text(molten_preserves_core::view::FieldLabel("current"), pass_or_deny(input.is_current)),
        tagged_texts("revoked", input.revoked_refs),
        tagged_texts("diagnostics", input.diagnostics),
        crate::codec::shapes::checks_value(&[
            ("canonical-ref-binding", "pass"),
            ("scope-bound", "pass"),
            ("typed-admission", "pass"),
            ("non-authority-evidence-separated", "pass"),
        ]),
    ]))
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn parse_evidence_admission(value: &PackedValue) -> crate::failure::Result<EvidenceAdmission> {
    let message = "expected <retention-evidence-admission-v1 ...>";
    let fields =
        expect_fields(value, molten_preserves_core::view::FieldLabel("retention-evidence-admission-v1"), 15, message)?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::RETENTION_EVIDENCE_ADMISSION_SCHEMA,
        molten_preserves_core::view::FieldLabel("retention evidence admission schema"),
    )?;
    let kind = record_string(&fields[1], "kind")?;
    validate_admission_kind(&kind)?;
    let decision = record_string(&fields[2], "decision")?;
    validate_decision(&decision)?;
    let requester_ref = record_ref(&fields[3], "requester")?;
    let (object_ref, object_kind) = parse_object_value(&fields[4])?;
    let retention_class = record_string(&fields[5], "class")?;
    validate_class(&retention_class)?;
    let action = record_string(&fields[6], "action")?;
    validate_action(&action)?;
    let bound_refs = record_ref_sequence(&fields[7], "bound")?;
    let retained_refs = record_ref_sequence(&fields[8], "retained")?;
    let remote_refs = record_ref_sequence(&fields[9], "remote")?;
    let is_reference_index_complete = record_pass_bool(&fields[10], "reference-index-complete")?;
    let is_current = record_pass_bool(&fields[11], "current")?;
    let revoked_refs = record_ref_sequence(&fields[12], "revoked")?;
    let diagnostics = record_string_sequence(&fields[13], "diagnostics")?;
    require_check(
        &parse_checks(&fields[14])?,
        "typed-admission",
        molten_preserves_core::view::FieldLabel("retention evidence admission"),
    )?;
    debug_assert!(!object_ref.is_empty());
    debug_assert!(!requester_ref.is_empty());
    Ok(EvidenceAdmission {
        admission_ref: molten_preserves_core::build::canonical_hash(value),
        kind,
        decision,
        requester_ref,
        object_ref,
        object_kind,
        retention_class,
        action,
        bound_refs,
        retained_refs,
        remote_refs,
        is_reference_index_complete,
        is_current,
        revoked_refs,
        diagnostics,
        value: value.clone(),
    })
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn read_evidence_admission<S: crate::port::Store + ?Sized>(
    store: &S,
    admission_ref: &str,
) -> crate::failure::Result<EvidenceAdmission, crate::failure::PortError<S::Error>> {
    require_ref(admission_ref, molten_preserves_core::view::FieldLabel("retention evidence admission ref"))?;
    let value = crate::port::fetch(store, crate::port::Directory::Admissions, admission_ref)?;
    Ok(parse_evidence_admission(&value)?)
}

fn validate_admission_input(input: &EvidenceAdmissionInput<'_>) -> crate::failure::Result<()> {
    validate_admission_kind(input.kind)?;
    validate_decision(input.decision)?;
    require_ref(input.requester_ref, molten_preserves_core::view::FieldLabel("retention admission requester ref"))?;
    require_ref(input.object_ref, molten_preserves_core::view::FieldLabel("retention admission object ref"))?;
    validate_name(input.object_kind, molten_preserves_core::view::FieldLabel("retention admission object kind"))?;
    validate_class(input.retention_class)?;
    validate_action(input.action)?;
    validate_refs(input.bound_refs, "retention admission bound ref")?;
    validate_refs(input.retained_refs, "retention admission retained ref")?;
    validate_refs(input.remote_refs, "retention admission remote ref")?;
    validate_refs(input.revoked_refs, "retention admission revoked ref")?;
    ensure_diagnostic_count(input.diagnostics, "retention admission diagnostics")
}

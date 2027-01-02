//! The remote GC clearance artifact.

use molten_preserves_core::model::*;

use crate::codec::reader::*;
use crate::codec::shapes::*;
use crate::guard::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vocab::*;

/// The fields of a remote GC clearance before encoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteGcClearanceInput<'a> {
    pub decision: &'a str,
    pub requester_ref: &'a str,
    pub peer_ref: &'a str,
    pub object_ref: &'a str,
    pub object_kind: &'a str,
    pub retention_class: &'a str,
    pub action: &'a str,
    pub remote_ref: &'a str,
    pub policy_ref: &'a str,
    pub authority_ref: &'a str,
    pub evidence_refs: &'a [String],
    pub retained_refs: &'a [String],
    pub is_current: bool,
    pub revoked_refs: &'a [String],
    pub diagnostics: &'a [String],
}

/// A decoded `retention-remote-gc-clearance-v1` record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteGcClearance {
    pub clearance_ref: String,
    pub decision: String,
    pub requester_ref: String,
    pub peer_ref: String,
    pub object_ref: String,
    pub object_kind: String,
    pub retention_class: String,
    pub action: String,
    pub remote_ref: String,
    pub policy_ref: String,
    pub authority_ref: String,
    pub evidence_refs: Vec<String>,
    pub retained_refs: Vec<String>,
    pub is_current: bool,
    pub revoked_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

fn validate_remote_gc_clearance_input(input: &RemoteGcClearanceInput<'_>) -> crate::failure::Result<()> {
    validate_decision(input.decision)?;
    require_ref(
        input.requester_ref,
        molten_preserves_core::view::FieldLabel("retention remote clearance requester ref"),
    )?;
    require_ref(input.peer_ref, molten_preserves_core::view::FieldLabel("retention remote clearance peer ref"))?;
    require_ref(input.object_ref, molten_preserves_core::view::FieldLabel("retention remote clearance object ref"))?;
    validate_name(
        input.object_kind,
        molten_preserves_core::view::FieldLabel("retention remote clearance object kind"),
    )?;
    validate_class(input.retention_class)?;
    validate_action(input.action)?;
    require_ref(input.remote_ref, molten_preserves_core::view::FieldLabel("retention remote clearance remote ref"))?;
    require_ref(input.policy_ref, molten_preserves_core::view::FieldLabel("retention remote clearance policy ref"))?;
    require_ref(
        input.authority_ref,
        molten_preserves_core::view::FieldLabel("retention remote clearance authority ref"),
    )?;
    validate_refs(input.evidence_refs, "retention remote clearance evidence ref")?;
    validate_refs(input.retained_refs, "retention remote clearance retained ref")?;
    validate_refs(input.revoked_refs, "retention remote clearance revoked ref")?;
    ensure_diagnostic_count(input.diagnostics, "retention remote clearance diagnostics")?;
    debug_assert!(!input.peer_ref.is_empty());
    debug_assert!(!input.remote_ref.is_empty());
    Ok(())
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// The canonical clearance record for a validated `input`.
pub fn remote_gc_clearance_value(input: &RemoteGcClearanceInput<'_>) -> crate::failure::Result<PackedValue> {
    validate_remote_gc_clearance_input(input)?;
    debug_assert!(!input.object_ref.is_empty());
    debug_assert!(!input.authority_ref.is_empty());
    Ok(molten_preserves_core::build::record("retention-remote-gc-clearance-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RETENTION_REMOTE_GC_CLEARANCE_SCHEMA),
        tagged_text(molten_preserves_core::view::FieldLabel("decision"), input.decision),
        tagged_text(molten_preserves_core::view::FieldLabel("requester"), input.requester_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("peer"), input.peer_ref),
        object_value(crate::codec::shapes::ObjectIdentity {
            object_ref: input.object_ref,
            object_kind: input.object_kind,
        }),
        tagged_text(molten_preserves_core::view::FieldLabel("class"), input.retention_class),
        tagged_text(molten_preserves_core::view::FieldLabel("action"), input.action),
        tagged_text(molten_preserves_core::view::FieldLabel("remote"), input.remote_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("policy"), input.policy_ref),
        tagged_text(molten_preserves_core::view::FieldLabel("authority"), input.authority_ref),
        tagged_texts("evidence", input.evidence_refs),
        tagged_texts("retained", input.retained_refs),
        tagged_text(molten_preserves_core::view::FieldLabel("current"), pass_or_deny(input.is_current)),
        tagged_texts("revoked", input.revoked_refs),
        tagged_texts("diagnostics", input.diagnostics),
        checks_value(&[
            ("canonical-ref-binding", "pass"),
            ("peer-bound", "pass"),
            ("scope-bound", "pass"),
            ("remote-ref-bound", "pass"),
            ("non-authority-evidence-separated", "pass"),
        ]),
    ]))
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// Decodes and checks a clearance record.
pub fn parse_remote_gc_clearance(value: &PackedValue) -> crate::failure::Result<RemoteGcClearance> {
    let fields = expect_fields(
        value,
        molten_preserves_core::view::FieldLabel("retention-remote-gc-clearance-v1"),
        16,
        "expected <retention-remote-gc-clearance-v1 ...>",
    )?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::RETENTION_REMOTE_GC_CLEARANCE_SCHEMA,
        molten_preserves_core::view::FieldLabel("retention remote GC clearance schema"),
    )?;
    let decision = record_string(&fields[1], "decision")?;
    validate_decision(&decision)?;
    let requester_ref = record_ref(&fields[2], "requester")?;
    let peer_ref = record_ref(&fields[3], "peer")?;
    let (object_ref, object_kind) = parse_object_value(&fields[4])?;
    let retention_class = record_string(&fields[5], "class")?;
    validate_class(&retention_class)?;
    let action = record_string(&fields[6], "action")?;
    validate_action(&action)?;
    let remote_ref = record_ref(&fields[7], "remote")?;
    let policy_ref = record_ref(&fields[8], "policy")?;
    let authority_ref = record_ref(&fields[9], "authority")?;
    let evidence_refs = record_ref_sequence(&fields[10], "evidence")?;
    let retained_refs = record_ref_sequence(&fields[11], "retained")?;
    let is_current = record_pass_bool(&fields[12], "current")?;
    let revoked_refs = record_ref_sequence(&fields[13], "revoked")?;
    let diagnostics = record_string_sequence(&fields[14], "diagnostics")?;
    require_check(
        &parse_checks(&fields[15])?,
        "peer-bound",
        molten_preserves_core::view::FieldLabel("retention remote GC clearance"),
    )?;
    debug_assert!(!object_ref.is_empty());
    debug_assert!(!peer_ref.is_empty());
    Ok(RemoteGcClearance {
        clearance_ref: molten_preserves_core::build::canonical_hash(value),
        decision,
        requester_ref,
        peer_ref,
        object_ref,
        object_kind,
        retention_class,
        action,
        remote_ref,
        policy_ref,
        authority_ref,
        evidence_refs,
        retained_refs,
        is_current,
        revoked_refs,
        diagnostics,
        value: value.clone(),
    })
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// The stored clearance under `clearance_ref`, decoded and checked.
pub fn read_remote_gc_clearance<S: crate::port::Store + ?Sized>(
    store: &S,
    clearance_ref: &str,
) -> crate::failure::Result<RemoteGcClearance, crate::failure::PortError<S::Error>> {
    require_ref(clearance_ref, molten_preserves_core::view::FieldLabel("retention remote GC clearance ref"))?;
    let value = crate::port::fetch(store, crate::port::Directory::RemoteClearances, clearance_ref)?;
    Ok(parse_remote_gc_clearance(&value)?)
}

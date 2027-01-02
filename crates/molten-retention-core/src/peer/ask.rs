//! The remote GC clearance request a requester sends to the peer holding a remote copy.

use molten_preserves_core::model::*;

use crate::codec::reader::*;
use crate::codec::shapes::*;
use crate::guard::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vocab::*;

/// The fields of a clearance request before encoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteGcClearanceRequestInput<'a> {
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
}

/// A decoded `retention-remote-gc-clearance-request-v1` record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteGcClearanceRequest {
    pub request_ref: String,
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
    pub value: PackedValue,
}

/// Checks every reference, name, class, and action of a clearance request.
pub fn validate_remote_gc_clearance_request_input(
    input: &RemoteGcClearanceRequestInput<'_>,
) -> crate::failure::Result<()> {
    require_ref(
        input.requester_ref,
        molten_preserves_core::view::FieldLabel("retention remote clearance request requester ref"),
    )?;
    require_ref(
        input.peer_ref,
        molten_preserves_core::view::FieldLabel("retention remote clearance request peer ref"),
    )?;
    require_ref(
        input.object_ref,
        molten_preserves_core::view::FieldLabel("retention remote clearance request object ref"),
    )?;
    validate_name(
        input.object_kind,
        molten_preserves_core::view::FieldLabel("retention remote clearance request object kind"),
    )?;
    validate_class(input.retention_class)?;
    validate_action(input.action)?;
    require_ref(
        input.remote_ref,
        molten_preserves_core::view::FieldLabel("retention remote clearance request remote ref"),
    )?;
    require_ref(
        input.policy_ref,
        molten_preserves_core::view::FieldLabel("retention remote clearance request policy ref"),
    )?;
    require_ref(
        input.authority_ref,
        molten_preserves_core::view::FieldLabel("retention remote clearance request authority ref"),
    )?;
    validate_refs(input.evidence_refs, "retention remote clearance request evidence ref")?;
    debug_assert!(!input.requester_ref.is_empty());
    debug_assert!(!input.peer_ref.is_empty());
    Ok(())
}

fn validate_remote_gc_clearance_request(request: &RemoteGcClearanceRequest) -> crate::failure::Result<()> {
    validate_remote_gc_clearance_request_input(&RemoteGcClearanceRequestInput {
        requester_ref: &request.requester_ref,
        peer_ref: &request.peer_ref,
        object_ref: &request.object_ref,
        object_kind: &request.object_kind,
        retention_class: &request.retention_class,
        action: &request.action,
        remote_ref: &request.remote_ref,
        policy_ref: &request.policy_ref,
        authority_ref: &request.authority_ref,
        evidence_refs: &request.evidence_refs,
    })
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// The canonical clearance request record for a validated `input`.
pub fn remote_gc_clearance_request_value(
    input: &RemoteGcClearanceRequestInput<'_>,
) -> crate::failure::Result<PackedValue> {
    validate_remote_gc_clearance_request_input(input)?;
    debug_assert!(!input.object_ref.is_empty());
    debug_assert!(!input.remote_ref.is_empty());
    Ok(molten_preserves_core::build::record("retention-remote-gc-clearance-request-v1", vec![
        molten_preserves_core::build::string(
            molten_preserves_core::schema::RETENTION_REMOTE_GC_CLEARANCE_REQUEST_SCHEMA,
        ),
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
        checks_value(&[("request-scope-bound", "pass"), ("peer-bound", "pass")]),
    ]))
}

// r[impl molten.resources.no_std_retention_and_resources_kernels]
/// Decodes and checks a clearance request record.
pub fn parse_remote_gc_clearance_request(value: &PackedValue) -> crate::failure::Result<RemoteGcClearanceRequest> {
    let fields = expect_fields(
        value,
        molten_preserves_core::view::FieldLabel("retention-remote-gc-clearance-request-v1"),
        11,
        "expected <retention-remote-gc-clearance-request-v1 ...>",
    )?;
    require_schema(
        &fields[0],
        molten_preserves_core::schema::RETENTION_REMOTE_GC_CLEARANCE_REQUEST_SCHEMA,
        molten_preserves_core::view::FieldLabel("retention remote clearance request schema"),
    )?;
    require_check(
        &parse_checks(&fields[10])?,
        "request-scope-bound",
        molten_preserves_core::view::FieldLabel("retention remote clearance request"),
    )?;
    let (object_ref, object_kind) = parse_object_value(&fields[3])?;
    let request = RemoteGcClearanceRequest {
        request_ref: molten_preserves_core::build::canonical_hash(value),
        requester_ref: record_ref(&fields[1], "requester")?,
        peer_ref: record_ref(&fields[2], "peer")?,
        object_ref,
        object_kind,
        retention_class: record_string(&fields[4], "class")?,
        action: record_string(&fields[5], "action")?,
        remote_ref: record_ref(&fields[6], "remote")?,
        policy_ref: record_ref(&fields[7], "policy")?,
        authority_ref: record_ref(&fields[8], "authority")?,
        evidence_refs: record_ref_sequence(&fields[9], "evidence")?,
        value: value.clone(),
    };
    validate_remote_gc_clearance_request(&request)?;
    debug_assert!(!request.request_ref.is_empty());
    debug_assert!(!request.object_ref.is_empty());
    Ok(request)
}

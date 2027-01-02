//! Coordination requests: one primitive operation on one key, bound to an operation id and a
//! declared read-consistency mode.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlRequestInput {
    pub service: String,
    pub operation: String,
    pub key: String,
    pub client_session: String,
    pub operation_id_ref: String,
    pub read_consistency_mode: String,
    pub payload: Option<molten_preserves_core::model::PackedValue>,
    pub authority_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub policy_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlRequest {
    pub request_ref: String,
    pub service: String,
    pub operation: String,
    pub key: String,
    pub client_session: String,
    pub operation_id_ref: String,
    pub read_consistency_mode: String,
    pub payload: Option<molten_preserves_core::model::PackedValue>,
    pub authority_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub value: molten_preserves_core::model::PackedValue,
}

// r[impl molten.coordination.read_consistency_modes]
pub fn control_request_value(
    input: &ControlRequestInput,
) -> crate::denial::Result<molten_preserves_core::model::PackedValue> {
    crate::checks::validate_request_fields(input)?;
    debug_assert!(!input.service.is_empty());
    debug_assert!(!input.operation.is_empty());
    Ok(molten_preserves_core::build::record("coordination-request-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::COORDINATION_REQUEST_SCHEMA),
        molten_preserves_core::build::record("service", vec![molten_preserves_core::build::string(&input.service)]),
        molten_preserves_core::build::record("operation", vec![molten_preserves_core::build::string(&input.operation)]),
        molten_preserves_core::build::record("key", vec![molten_preserves_core::build::string(&input.key)]),
        molten_preserves_core::build::record("client-session", vec![molten_preserves_core::build::string(
            &input.client_session,
        )]),
        molten_preserves_core::build::record("operation-id", vec![molten_preserves_core::build::string(
            &input.operation_id_ref,
        )]),
        molten_preserves_core::build::record("read-consistency", vec![molten_preserves_core::build::string(
            &input.read_consistency_mode,
        )]),
        molten_preserves_core::build::record("payload", vec![crate::values::optional_value(input.payload.as_ref())]),
        molten_preserves_core::build::record("authority", vec![crate::values::strings_sequence(&input.authority_refs)]),
        molten_preserves_core::build::record("resource", vec![crate::values::strings_sequence(&input.resource_refs)]),
        molten_preserves_core::build::record("policy", vec![crate::values::strings_sequence(&input.policy_refs)]),
        crate::values::checks_value(&[
            ("control-plane-command", "pass"),
            ("operation-id-bound", "pass"),
            ("read-consistency-declared", "pass"),
            ("deny-by-default-authority", "pass"),
        ]),
    ]))
}

pub fn parse_control_request(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::denial::Result<ControlRequest> {
    let fields = crate::values::simple_record(value, "coordination-request-v1", 12)?;
    crate::values::require_schema(
        &fields[0],
        molten_preserves_core::schema::COORDINATION_REQUEST_SCHEMA,
        crate::refcheck::FieldLabel("coordination request schema"),
    )?;
    let input = ControlRequestInput {
        service: crate::values::record_string(&fields[1], "service")?,
        operation: crate::values::record_string(&fields[2], "operation")?,
        key: crate::values::record_string(&fields[3], "key")?,
        client_session: crate::values::record_string(&fields[4], "client-session")?,
        operation_id_ref: crate::values::record_ref(&fields[5], "operation-id")?,
        read_consistency_mode: crate::values::record_string(&fields[6], "read-consistency")?,
        payload: crate::values::record_optional_value(&fields[7], "payload")?,
        authority_refs: crate::values::record_ref_sequence(&fields[8], "authority")?,
        resource_refs: crate::values::record_ref_sequence(&fields[9], "resource")?,
        policy_refs: crate::values::record_ref_sequence(&fields[10], "policy")?,
    };
    crate::checks::validate_request_fields(&input)?;
    crate::values::require_check(
        &crate::values::parse_checks(&fields[11])?,
        "control-plane-command",
        crate::refcheck::FieldLabel("coordination request"),
    )?;
    debug_assert_eq!(fields.len(), 12);
    debug_assert!(!input.service.is_empty());
    Ok(ControlRequest {
        request_ref: crate::values::canonical_hash(value),
        service: input.service,
        operation: input.operation,
        key: input.key,
        client_session: input.client_session,
        operation_id_ref: input.operation_id_ref,
        read_consistency_mode: input.read_consistency_mode,
        payload: input.payload,
        authority_refs: input.authority_refs,
        resource_refs: input.resource_refs,
        policy_refs: input.policy_refs,
        value: value.clone(),
    })
}

//! Coordination status assertions: dataspace observations bound to a control-plane receipt.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlStatusAssertion {
    pub assertion_ref: String,
    pub service: String,
    pub key: String,
    pub read_consistency_mode: String,
    pub state_ref: String,
    /// Control-plane receipt the observation is bound to: the Raft commit receipt of a mutation or
    /// the registry read receipt of a read. The coordination receipt in turn lists this
    /// assertion's ref.
    pub control_plane_receipt_ref: String,
    pub value: molten_preserves_core::model::PackedValue,
}

#[derive(Debug, Clone, Copy)]
pub struct StatusAssertionInput<'a> {
    pub service: &'a str,
    pub key: &'a str,
    pub read_consistency_mode: &'a str,
    pub fact: &'a molten_preserves_core::model::PackedValue,
    pub state_ref: &'a str,
    pub control_plane_receipt_ref: &'a str,
}

// r[impl molten.coordination.read_consistency_modes]
/// v3 binds the control-plane receipt (Raft commit receipt or registry read receipt) instead of the
/// coordination receipt, so the coordination receipt can list this assertion's exact ref; v2
/// receipts listed a discarded placeholder assertion. `committed-state-bound` passes for
/// `local-committed` assertions.
pub fn control_status_assertion_value(
    input: StatusAssertionInput<'_>,
) -> crate::denial::Result<molten_preserves_core::model::PackedValue> {
    crate::checks::validate_service(input.service)?;
    crate::checks::validate_key(input.key)?;
    crate::checks::validate_read_consistency_mode(input.read_consistency_mode)?;
    crate::refcheck::validate_ref(input.state_ref, crate::refcheck::FieldLabel("coordination assertion state ref"))?;
    crate::refcheck::validate_ref(
        input.control_plane_receipt_ref,
        crate::refcheck::FieldLabel("coordination assertion control-plane receipt ref"),
    )?;
    let committed = if input.read_consistency_mode == crate::vocab::READ_CONSISTENCY_LOCAL_COMMITTED {
        "pass"
    } else {
        "diagnostic"
    };
    debug_assert!(!input.service.is_empty());
    debug_assert!(!input.key.is_empty());
    Ok(molten_preserves_core::build::record("coordination-status-assertion-v3", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::COORDINATION_STATUS_ASSERTION_SCHEMA),
        molten_preserves_core::build::record("service", vec![molten_preserves_core::build::string(input.service)]),
        molten_preserves_core::build::record("key", vec![molten_preserves_core::build::string(input.key)]),
        molten_preserves_core::build::record("read-consistency", vec![molten_preserves_core::build::string(
            input.read_consistency_mode,
        )]),
        molten_preserves_core::build::record("fact", vec![input.fact.clone()]),
        molten_preserves_core::build::record("state", vec![molten_preserves_core::build::string(input.state_ref)]),
        molten_preserves_core::build::record("control-plane-receipt", vec![molten_preserves_core::build::string(
            input.control_plane_receipt_ref,
        )]),
        crate::values::checks_value(&[
            ("dataspace-observation-only", "pass"),
            ("read-consistency-declared", "pass"),
            ("committed-state-bound", committed),
        ]),
    ]))
}

pub fn parse_control_status_assertion(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::denial::Result<ControlStatusAssertion> {
    let fields = crate::values::simple_record(value, "coordination-status-assertion-v3", 8)?;
    crate::values::require_schema(
        &fields[0],
        molten_preserves_core::schema::COORDINATION_STATUS_ASSERTION_SCHEMA,
        crate::refcheck::FieldLabel("coordination assertion schema"),
    )?;
    let service = crate::values::record_string(&fields[1], "service")?;
    let key = crate::values::record_string(&fields[2], "key")?;
    let read_consistency_mode = crate::values::record_string(&fields[3], "read-consistency")?;
    let state_ref = crate::values::record_ref(&fields[5], "state")?;
    let control_plane_receipt_ref = crate::values::record_ref(&fields[6], "control-plane-receipt")?;
    crate::checks::validate_read_consistency_mode(&read_consistency_mode)?;
    crate::values::require_check(
        &crate::values::parse_checks(&fields[7])?,
        "dataspace-observation-only",
        crate::refcheck::FieldLabel("coordination assertion"),
    )?;
    debug_assert_eq!(fields.len(), 8);
    debug_assert!(!read_consistency_mode.is_empty());
    Ok(ControlStatusAssertion {
        assertion_ref: crate::values::canonical_hash(value),
        service,
        key,
        read_consistency_mode,
        state_ref,
        control_plane_receipt_ref,
        value: value.clone(),
    })
}

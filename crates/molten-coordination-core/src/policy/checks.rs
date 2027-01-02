//! Field validation for coordination manifests, requests, receipts, and transitions.

/// The operations each service admits.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
const SERVICE_OPERATIONS: &[(&str, &[&str])] = &[
    (crate::vocab::SERVICE_LOCK, &[
        crate::vocab::OP_ACQUIRE,
        crate::vocab::OP_RELEASE,
        crate::vocab::OP_EXPIRE,
        crate::vocab::OP_READ,
    ]),
    (crate::vocab::SERVICE_QUEUE, &[
        crate::vocab::OP_ENQUEUE,
        crate::vocab::OP_DEQUEUE,
        crate::vocab::OP_READ,
    ]),
    (crate::vocab::SERVICE_SEMAPHORE, &[
        crate::vocab::OP_ACQUIRE,
        crate::vocab::OP_RELEASE,
        crate::vocab::OP_READ,
    ]),
    (crate::vocab::SERVICE_RATE_LIMIT, &[crate::vocab::OP_ACQUIRE, crate::vocab::OP_READ]),
    (crate::vocab::SERVICE_ELECTION, &[
        crate::vocab::OP_ELECT,
        crate::vocab::OP_RESIGN,
        crate::vocab::OP_EXPIRE,
        crate::vocab::OP_READ,
    ]),
    (crate::vocab::SERVICE_BARRIER, &[crate::vocab::OP_ARRIVE, crate::vocab::OP_READ]),
    (crate::vocab::SERVICE_REGISTRY, &[
        crate::vocab::OP_REGISTER,
        crate::vocab::OP_UNREGISTER,
        crate::vocab::OP_READ,
    ]),
];

pub fn validate_read_consistency_mode(value: &str) -> crate::denial::Result<()> {
    match value {
        crate::vocab::READ_CONSISTENCY_LINEARIZABLE
        | crate::vocab::READ_CONSISTENCY_LOCAL_COMMITTED
        | crate::vocab::READ_CONSISTENCY_LOCAL_STALE => Ok(()),
        _ => Err(invalid!("unsupported coordination read consistency mode {value}")),
    }
}

pub fn validate_service_id(value: &str) -> crate::denial::Result<()> {
    crate::refcheck::validate_non_empty(value, crate::refcheck::FieldLabel("coordination service id"))?;
    if value.starts_with("coordination:") {
        return Ok(());
    }
    Err(crate::denial::ControlError::Denied("coordination service id must start with coordination:"))
}

pub fn validate_services(values: &[String]) -> crate::denial::Result<()> {
    molten_preserves_core::bounded::ensure_count_at_most(
        values.len(),
        crate::vocab::MAX_COORDINATION_SERVICES,
        "coordination services",
    )?;
    if values.is_empty() {
        return Err(crate::denial::ControlError::Denied("coordination manifest requires at least one service"));
    }
    values.iter().try_for_each(|value| validate_service(value))
}

pub fn validate_service(value: &str) -> crate::denial::Result<()> {
    if SERVICE_OPERATIONS.iter().any(|(service, _)| *service == value) {
        return Ok(());
    }
    Err(invalid!("unsupported coordination service {value}"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceOperation<'a> {
    pub service: &'a str,
    pub operation: &'a str,
}

pub fn validate_operation(op: ServiceOperation<'_>) -> crate::denial::Result<()> {
    let is_valid = SERVICE_OPERATIONS
        .iter()
        .any(|(name, operations)| *name == op.service && operations.contains(&op.operation));
    if is_valid {
        return Ok(());
    }
    Err(invalid!("unsupported coordination operation {} for service {}", op.operation, op.service))
}

pub fn validate_key(value: &str) -> crate::denial::Result<()> {
    crate::refcheck::validate_non_empty(value, crate::refcheck::FieldLabel("coordination key"))?;
    Ok(molten_preserves_core::bounded::ensure_count_at_most(
        value.len(),
        crate::vocab::MAX_COORDINATION_KEY_LEN,
        "coordination key bytes",
    )?)
}

pub fn validate_session(value: &str) -> crate::denial::Result<()> {
    crate::refcheck::validate_non_empty(value, crate::refcheck::FieldLabel("coordination client session"))
}

pub fn validate_capacity(value: u64, label: &str) -> crate::denial::Result<()> {
    if value > 0 {
        return Ok(());
    }
    Err(invalid!("{label} must be positive"))
}

pub fn validate_decision(value: &str) -> crate::denial::Result<()> {
    match value {
        "pass" | "deny" => Ok(()),
        _ => Err(crate::denial::ControlError::Denied("coordination decision must be pass or deny")),
    }
}

/// Request fields: service and operation, key, session, operation id, read mode, and evidence refs.
pub fn validate_request_fields(input: &crate::petition::ControlRequestInput) -> crate::denial::Result<()> {
    validate_service(&input.service)?;
    validate_operation(ServiceOperation {
        service: &input.service,
        operation: &input.operation,
    })?;
    validate_key(&input.key)?;
    validate_session(&input.client_session)?;
    crate::refcheck::validate_ref(
        &input.operation_id_ref,
        crate::refcheck::FieldLabel("coordination operation id ref"),
    )?;
    validate_read_consistency_mode(&input.read_consistency_mode)?;
    crate::refcheck::validate_refs(&input.authority_refs, "coordination authority ref")?;
    crate::refcheck::validate_refs(&input.resource_refs, "coordination resource ref")?;
    crate::refcheck::validate_refs(&input.policy_refs, "coordination policy ref")
}

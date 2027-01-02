//! Request payload readers: tokens, items, participants, endpoints, candidacies, and lease lengths.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(crate) fn payload_token(request: &crate::petition::ControlRequest) -> crate::denial::Result<u64> {
    let payload = request
        .payload
        .as_ref()
        .ok_or_else(|| invalid!("coordination {} requires token payload", request.operation))?;
    let fields = crate::values::simple_record(payload, "token", 1)?;
    crate::values::required_u64(&fields[0], "coordination token")
}

pub(crate) fn payload_text(request: &crate::petition::ControlRequest, label: &str) -> crate::denial::Result<String> {
    let payload = request.payload.as_ref().ok_or_else(|| invalid!("coordination request requires {label} payload"))?;
    simple_payload_text(payload, label)
}

pub(crate) fn simple_payload_text(
    payload: &molten_preserves_core::model::PackedValue,
    label: &str,
) -> crate::denial::Result<String> {
    let fields = crate::values::simple_record(payload, label, 1)?;
    crate::values::required_string(&fields[0], label)
}

pub(crate) fn payload_endpoint(request: &crate::petition::ControlRequest) -> crate::denial::Result<(String, String)> {
    let payload = request
        .payload
        .as_ref()
        .ok_or(crate::denial::ControlError::Denied("coordination registry register requires endpoint payload"))?;
    let fields = crate::values::simple_record(payload, "endpoint", 2)?;
    let endpoint_ref = crate::values::required_string(&fields[0], "coordination endpoint ref")?;
    let evidence_ref = crate::values::required_string(&fields[1], "coordination endpoint evidence ref")?;
    crate::refcheck::validate_ref(&endpoint_ref, crate::refcheck::FieldLabel("coordination endpoint ref"))?;
    crate::refcheck::validate_ref(&evidence_ref, crate::refcheck::FieldLabel("coordination endpoint evidence ref"))?;
    Ok((endpoint_ref, evidence_ref))
}

/// Elect payloads: none (the session stands), `<candidate name>`, `<lease ttl>` (the session
/// stands), or `<candidate name <lease ttl>>`.
pub(crate) fn election_candidacy(
    request: &crate::petition::ControlRequest,
) -> crate::denial::Result<(String, Option<molten_preserves_core::model::PackedValue>)> {
    let Some(payload) = request.payload.as_ref() else {
        return Ok((request.client_session.clone(), None));
    };
    if payload.symbol_record_fields("lease", 1).is_some() {
        return Ok((request.client_session.clone(), Some(payload.clone())));
    }
    if let Some(fields) = payload.symbol_record_fields("candidate", 2) {
        let candidate = crate::values::required_string(&fields[0], "candidate")?;
        return Ok((candidate, Some(fields[1].clone())));
    }
    Ok((simple_payload_text(payload, "candidate")?, None))
}

/// The lease length of `<lease ttl>`, or `None` for no payload.
pub(crate) fn lease_ttl(
    payload: Option<&molten_preserves_core::model::PackedValue>,
) -> crate::denial::Result<Option<u64>> {
    payload
        .map(|value| {
            let fields = crate::values::simple_record(value, "lease", 1)?;
            crate::values::required_u64(&fields[0], "coordination lease ttl")
        })
        .transpose()
}

/// Lease expiry for a lock acquire or election granted at clock reading `now`.
pub(crate) fn payload_lease_expiry(
    payload: Option<&molten_preserves_core::model::PackedValue>,
    now: u64,
) -> crate::denial::Result<u64> {
    crate::chronology::lease_expiry(lease_ttl(payload)?, now)
}

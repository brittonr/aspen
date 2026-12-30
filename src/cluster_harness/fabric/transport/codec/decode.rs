use super::super::*;

pub(in super::super) fn strings_value<'a>(values: impl Iterator<Item = &'a str>) -> preserves::IOValue {
    crate::codec::sequence(values.map(crate::codec::string).collect())
}

pub(in super::super) fn checks(names: &[&str]) -> preserves::IOValue {
    crate::codec::record("checks", vec![strings_value(names.iter().copied())])
}

pub(in super::super) fn simple_record(
    value: &preserves::IOValue,
    label: &str,
    field_count: usize,
) -> crate::failures::Result<Vec<preserves::Value<preserves::IOValue>>> {
    let fields = value
        .collect_simple_record(label, Some(field_count))
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected <{label} ...>")))?;
    Ok(fields.iter().collect())
}

pub(in super::super) fn next<'a>(
    fields: &mut impl Iterator<Item = &'a preserves::Value<preserves::IOValue>>,
    label: &str,
) -> crate::failures::Result<&'a preserves::Value<preserves::IOValue>> {
    fields.next().ok_or_else(|| crate::failures::Failure::invalid_harness(format!("missing {label}")))
}

pub(in super::super) fn required_string(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> crate::failures::Result<String> {
    crate::codec::required_string_field(value, label)
}

pub(in super::super) fn required_ref(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> crate::failures::Result<String> {
    let reference = required_string(value, label)?;
    crate::codec::validate_content_ref(&reference)?;
    Ok(reference)
}

pub(in super::super) fn required_u64(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> crate::failures::Result<u64> {
    crate::codec::required_u64_field(value, label)
}

pub(in super::super) fn required_bool(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> crate::failures::Result<bool> {
    value
        .as_boolean()
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("expected bool for {label}")))
}

pub(in super::super) fn require_schema(
    value: &preserves::Value<preserves::IOValue>,
    expected: &str,
) -> crate::failures::Result<()> {
    let actual = required_string(value, "schema")?;
    if actual == expected {
        Ok(())
    } else {
        Err(crate::failures::Failure::invalid_harness(format!(
            "schema mismatch: expected {expected}, got {actual}"
        )))
    }
}

pub(in super::super) fn require_decision(value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<()> {
    let decision = required_string(value, "decision")?;
    if decision == PASS_DECISION {
        Ok(())
    } else {
        Err(crate::failures::Failure::invalid_harness(format!("participant decision must pass, got {decision}")))
    }
}

pub(in super::super) fn parse_role(value: &str) -> crate::failures::Result<EndpointParticipantRole> {
    match value {
        LISTENER_ROLE => Ok(EndpointParticipantRole::Listener),
        CLIENT_ROLE => Ok(EndpointParticipantRole::Client),
        other => Err(crate::failures::Failure::invalid_harness(format!("unsupported participant role {other}"))),
    }
}

pub(in super::super) fn parse_delivery(value: &str) -> crate::failures::Result<DeliveryOutcome> {
    match value {
        "not-attempted" => Ok(DeliveryOutcome::NotAttempted),
        "pending" => Ok(DeliveryOutcome::Pending),
        "delivered" => Ok(DeliveryOutcome::Delivered),
        "not-delivered" => Ok(DeliveryOutcome::NotDelivered),
        "uncertain" => Ok(DeliveryOutcome::Uncertain),
        other => Err(crate::failures::Failure::invalid_harness(format!("unsupported delivery outcome {other}"))),
    }
}

pub(in super::super) fn parse_retry(value: &str) -> crate::failures::Result<RetryDisposition> {
    match value {
        "not-applicable" => Ok(RetryDisposition::NotApplicable),
        "higher-level-policy-required" => Ok(RetryDisposition::HigherLevelPolicyRequired),
        "unsafe-without-reconciliation" => Ok(RetryDisposition::UnsafeWithoutReconciliation),
        other => Err(crate::failures::Failure::invalid_harness(format!("unsupported retry disposition {other}"))),
    }
}

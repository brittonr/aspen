//! Ref, decision, schema, and bound validators.

pub(in super::super) fn validate_decision(decision: &str) -> crate::failures::Result<()> {
    if matches!(decision, "pass" | "deny" | "fail") {
        Ok(())
    } else {
        Err(crate::failures::Failure::invalid_harness(format!("invalid node control decision `{decision}`")))
    }
}

pub(in super::super) fn validate_live_send_timeout(timeout_ms: u64) -> crate::failures::Result<()> {
    if timeout_ms == 0 {
        return Err(crate::failures::Failure::invalid_harness("node control live send timeout must be positive"));
    }
    if timeout_ms > super::super::vocabulary::settings::MAX_CONTROL_LIVE_SEND_TIMEOUT_MS {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "node control live send timeout exceeds bounded limit {MAX_CONTROL_LIVE_SEND_TIMEOUT_MS}",
            MAX_CONTROL_LIVE_SEND_TIMEOUT_MS = super::super::vocabulary::settings::MAX_CONTROL_LIVE_SEND_TIMEOUT_MS
        )));
    }
    Ok(())
}

pub(in super::super) fn validate_live_send_attempts(max_attempts: u64) -> crate::failures::Result<()> {
    if max_attempts == 0 {
        return Err(crate::failures::Failure::invalid_harness("node control live send attempts must be positive"));
    }
    if max_attempts > super::super::vocabulary::settings::MAX_CONTROL_LIVE_SEND_ATTEMPTS {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "node control live send attempts exceed bounded limit {MAX_CONTROL_LIVE_SEND_ATTEMPTS}",
            MAX_CONTROL_LIVE_SEND_ATTEMPTS = super::super::vocabulary::settings::MAX_CONTROL_LIVE_SEND_ATTEMPTS
        )));
    }
    Ok(())
}

pub(in super::super) fn validate_listener_event_limit(max_events: u64) -> crate::failures::Result<()> {
    if max_events > super::super::vocabulary::settings::MAX_CONTROL_LIVE_LISTENER_EVENTS {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "node control live listener max events exceeds bounded limit {MAX_CONTROL_LIVE_LISTENER_EVENTS}",
            MAX_CONTROL_LIVE_LISTENER_EVENTS = super::super::vocabulary::settings::MAX_CONTROL_LIVE_LISTENER_EVENTS
        )));
    }
    Ok(())
}

pub(in super::super) fn validate_supervisor_policy_bounds(value: u64, label: &str) -> crate::failures::Result<()> {
    if value > super::super::vocabulary::settings::MAX_CONTROL_SERVICE_TICKS {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "node control supervisor policy {label} exceeds bounded limit {MAX_CONTROL_SERVICE_TICKS}",
            MAX_CONTROL_SERVICE_TICKS = super::super::vocabulary::settings::MAX_CONTROL_SERVICE_TICKS
        )));
    }
    Ok(())
}

pub(in super::super) fn validate_service_tick_limit(max_ticks: u64) -> crate::failures::Result<usize> {
    if max_ticks == 0 {
        return Err(crate::failures::Failure::invalid_harness("node control service max ticks must be positive"));
    }
    if max_ticks > super::super::vocabulary::settings::MAX_CONTROL_SERVICE_TICKS {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "node control service max ticks exceeds bounded limit {MAX_CONTROL_SERVICE_TICKS}",
            MAX_CONTROL_SERVICE_TICKS = super::super::vocabulary::settings::MAX_CONTROL_SERVICE_TICKS
        )));
    }
    usize::try_from(max_ticks).map_err(|_| {
        crate::failures::Failure::invalid_harness("node control service max ticks does not fit this platform")
    })
}

// r[impl molten.node.control_service_pacing]
pub(in super::super) fn validate_service_tick_interval(tick_interval_ms: u64) -> crate::failures::Result<()> {
    if (1..=super::super::vocabulary::settings::MAX_CONTROL_SERVICE_TICK_INTERVAL_MS).contains(&tick_interval_ms) {
        return Ok(());
    }
    Err(crate::failures::Failure::invalid_harness(format!(
        "node control service tick interval must be within 1..={MAX} milliseconds",
        MAX = super::super::vocabulary::settings::MAX_CONTROL_SERVICE_TICK_INTERVAL_MS
    )))
}

pub(in super::super) fn validate_loop_request_limit(max_requests: u64) -> crate::failures::Result<usize> {
    if max_requests == 0 {
        return Err(crate::failures::Failure::invalid_harness("node control loop max requests must be positive"));
    }
    if max_requests > super::super::vocabulary::settings::MAX_CONTROL_LOOP_REQUESTS {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "node control loop max requests exceeds bounded limit {MAX_CONTROL_LOOP_REQUESTS}",
            MAX_CONTROL_LOOP_REQUESTS = super::super::vocabulary::settings::MAX_CONTROL_LOOP_REQUESTS
        )));
    }
    usize::try_from(max_requests).map_err(|_| {
        crate::failures::Failure::invalid_harness("node control loop max requests does not fit this platform")
    })
}

pub(in super::super) struct MemberRefCheck<'a> {
    pub(in super::super) actual: &'a str,
    pub(in super::super) expected: &'a str,
    pub(in super::super) label: &'a str,
}

pub(in super::super) fn validate_ingress_refs(refs: &[String], label: &str) -> crate::failures::Result<()> {
    for reference in refs {
        validate_ingress_ref(reference, crate::codec::FieldLabel(label))?;
    }
    Ok(())
}

pub(in super::super) fn validate_ingress_ref(
    reference: &str,
    label: crate::codec::FieldLabel<'_>,
) -> crate::failures::Result<()> {
    let label = label.as_str();
    crate::codec::validate_content_ref(reference).map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("{label} must be a canonical blake3 content ref: {error}"))
    })
}

pub(in super::super) fn validate_member_ref(check: MemberRefCheck<'_>) -> crate::failures::Result<()> {
    if check.actual == check.expected {
        Ok(())
    } else {
        Err(crate::failures::Failure::invalid_harness(format!(
            "{} ref {} does not match {}",
            check.label, check.actual, check.expected
        )))
    }
}

pub(in super::super) fn validate_optional_member_ref(
    value: Option<&preserves::IOValue>,
    expected_ref: Option<&str>,
    label: &str,
) -> crate::failures::Result<()> {
    match (value, expected_ref) {
        (Some(value), Some(expected)) => validate_member_ref(MemberRefCheck {
            actual: &crate::codec::canonical_hash(value)?,
            expected,
            label,
        }),
        (Some(_), None) => Err(crate::failures::Failure::invalid_harness(format!("{label} value present without ref"))),
        (None, Some(expected)) => {
            Err(crate::failures::Failure::invalid_harness(format!("{label} ref {expected} present without value")))
        }
        (None, None) => Ok(()),
    }
}

pub(in super::super) fn require_schema(
    value: &preserves::Value<preserves::IOValue>,
    expected: &str,
    context: crate::codec::FieldLabel<'_>,
) -> crate::failures::Result<()> {
    let context = context.as_str();
    let actual = value
        .as_string()
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("{context} schema must be a string")))?;
    if actual == expected {
        Ok(())
    } else {
        Err(crate::failures::Failure::invalid_harness(format!(
            "{context} schema mismatch: expected {expected}, got {actual}"
        )))
    }
}

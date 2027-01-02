use super::*;

pub(super) const HTTP3_IROH_READBACK_ADAPTER_SCHEMA: &str = "molten.operator.http3-iroh-readback-adapter.v1";
pub(super) const HTTP3_METHOD_GET: &str = "GET";
pub(super) const HTTP3_METHOD_HEAD: &str = "HEAD";
pub(super) const HTTP3_ADAPTER_DIAGNOSTIC_CAPACITY: usize = 12;
pub(super) const HTTP3_STATUS_OK: u16 = 200;
pub(super) const HTTP3_STATUS_FORBIDDEN: u16 = 403;

#[derive(Debug, Clone)]
pub struct Http3IrohReadbackInput<'a> {
    pub method: &'a str,
    pub route: &'a str,
    pub session_ref: &'a str,
    pub requester_ref: &'a str,
    pub object_ref: &'a str,
    pub requested_range: Option<Range>,
    pub manifest: Option<&'a ChunkManifest>,
    pub chunk_bytes: std::collections::BTreeMap<String, Vec<u8>>,
    pub visibility: Visibility,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Http3IrohReadbackDecision {
    pub decision: String,
    pub status: u16,
    pub bytes: Vec<u8>,
    pub gateway_receipt_value: Option<IoValue>,
    pub diagnostics: Vec<String>,
    pub receipt_value: IoValue,
}

pub fn handle_http3_iroh_readback(input: &Http3IrohReadbackInput<'_>) -> Result<Http3IrohReadbackDecision> {
    validate_http3_adapter_input(input)?;
    debug_assert!(!input.route.trim().is_empty());
    let mut diagnostics = Vec::with_capacity(HTTP3_ADAPTER_DIAGNOSTIC_CAPACITY);
    if !matches!(input.method, HTTP3_METHOD_GET | HTTP3_METHOD_HEAD) {
        diagnostics.push(format!("HTTP3-over-Iroh method {} is read-only unsupported", input.method));
    }
    if !diagnostics.is_empty() {
        return denied_iroh_readback(input, diagnostics);
    }
    let read = ReadInput {
        object_ref: input.object_ref.to_string(),
        member: Some(input.route.to_string()),
        requested_range: input.requested_range,
        requester_ref: input.requester_ref.to_string(),
        manifest: input.manifest,
        visibility: input.visibility.clone(),
    };
    let gateway = gateway_outcome(input, &read)?;
    diagnostics.extend(gateway.diagnostics.iter().cloned());
    let decision = if diagnostics.is_empty() && gateway.decision == "pass" {
        "pass"
    } else {
        "deny"
    };
    let status = http3_status_for_decision(decision);
    debug_assert_eq!(decision == "pass", status == HTTP3_STATUS_OK);
    let receipt_value =
        http3_adapter_receipt_value(input, decision, status, Some(&gateway.receipt_value), &diagnostics)?;
    Ok(Http3IrohReadbackDecision {
        decision: decision.to_string(),
        status,
        bytes: if decision == "pass" { gateway.bytes } else { Vec::new() },
        gateway_receipt_value: Some(gateway.receipt_value),
        diagnostics,
        receipt_value,
    })
}

pub(super) fn denied_iroh_readback(
    input: &Http3IrohReadbackInput<'_>,
    diagnostics: Vec<String>,
) -> Result<Http3IrohReadbackDecision> {
    let status = http3_status_for_decision("deny");
    let receipt_value = http3_adapter_receipt_value(input, "deny", status, None, &diagnostics)?;
    Ok(Http3IrohReadbackDecision {
        decision: "deny".to_string(),
        status,
        bytes: Vec::new(),
        gateway_receipt_value: None,
        diagnostics,
        receipt_value,
    })
}

/// A ranged read verifies the requested window; any other read decides from the
/// manifest alone.
pub(super) fn gateway_outcome(input: &Http3IrohReadbackInput<'_>, read: &ReadInput<'_>) -> Result<Http3GatewayOutcome> {
    if input.requested_range.is_some() && input.manifest.is_some() {
        let range = verify_range(&RangeVerificationInput {
            read: read.clone(),
            chunk_bytes: input.chunk_bytes.clone(),
        })?;
        let bytes = if range.decision == "pass" && input.method != HTTP3_METHOD_HEAD {
            range.bytes
        } else {
            Vec::new()
        };
        debug_assert!(input.requested_range.is_some());
        return Ok(Http3GatewayOutcome {
            decision: range.decision,
            bytes,
            receipt_value: range.receipt_value,
            diagnostics: range.diagnostics,
        });
    }
    let decision = decide_readback(read)?;
    debug_assert!(matches!(decision.decision.as_str(), "pass" | "deny"));
    Ok(Http3GatewayOutcome {
        decision: decision.decision,
        bytes: Vec::new(),
        receipt_value: decision.receipt_value,
        diagnostics: decision.diagnostics,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Http3GatewayOutcome {
    pub(super) decision: String,
    pub(super) bytes: Vec<u8>,
    pub(super) receipt_value: IoValue,
    pub(super) diagnostics: Vec<String>,
}

pub(super) fn validate_http3_adapter_input(input: &Http3IrohReadbackInput<'_>) -> Result<()> {
    if input.route.trim().is_empty() {
        return Err(Failure::invalid_harness("HTTP3-over-Iroh route must not be empty"));
    }
    validate_content_ref(input.session_ref)?;
    validate_content_ref(input.requester_ref)?;
    validate_content_ref(input.object_ref)
}

pub(super) fn http3_status_for_decision(decision: &str) -> u16 {
    if decision == "pass" {
        HTTP3_STATUS_OK
    } else {
        HTTP3_STATUS_FORBIDDEN
    }
}

pub(super) fn http3_adapter_receipt_value(
    input: &Http3IrohReadbackInput<'_>,
    decision: &str,
    status: u16,
    gateway_receipt_value: Option<&IoValue>,
    diagnostics: &[String],
) -> Result<IoValue> {
    let gateway_receipt_ref = gateway_receipt_value.map(crate::codec::canonical_hash).transpose()?;
    debug_assert!(matches!(decision, "pass" | "deny"));
    debug_assert!(matches!(status, HTTP3_STATUS_OK | HTTP3_STATUS_FORBIDDEN));
    Ok(record("http3-iroh-readback-adapter-v1", vec![
        string(HTTP3_IROH_READBACK_ADAPTER_SCHEMA),
        record("decision", vec![string(decision)]),
        record("status", vec![string(status.to_string())]),
        record("method", vec![string(input.method)]),
        record("route", vec![string(input.route)]),
        record("session", vec![string(input.session_ref)]),
        record("requester", vec![string(input.requester_ref)]),
        record("object", vec![string(input.object_ref)]),
        record("gateway-receipt", vec![optional_str(gateway_receipt_ref.as_deref())]),
        record("diagnostics", vec![string_sequence(diagnostics)]),
        record("checks", vec![sequence(vec![
            check_record(
                "delegated-to-canonical-gateway",
                CheckStatus(if gateway_receipt_ref.is_some() { "pass" } else { "fail" }),
            ),
            check_record("http-transport-is-not-authority", CheckStatus("pass")),
            check_record("preserves-identity-boundary", CheckStatus("pass")),
        ])]),
    ]))
}

pub(super) fn optional_str(value: Option<&str>) -> IoValue {
    value.map_or_else(|| record("none", Vec::new()), string)
}

pub(super) fn string_sequence(values: &[String]) -> IoValue {
    sequence(values.iter().map(string).collect())
}

pub(super) struct CheckStatus<'a>(pub(super) &'a str);

pub(super) fn check_record(name: &str, status: CheckStatus<'_>) -> IoValue {
    record("check", vec![string(name), string(status.0)])
}

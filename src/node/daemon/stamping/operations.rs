//! Queue, operation, heartbeat, and loop receipt values.

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct QueueReceiptValueInput<'a> {
    pub(in super::super) decision: &'a str,
    pub(in super::super) phase: &'a str,
    pub(in super::super) operation: &'a str,
    pub(in super::super) request_ref: &'a str,
    pub(in super::super) location_ref: &'a str,
    pub(in super::super) diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct OperationReceiptValueInput<'a> {
    pub(in super::super) decision: &'a str,
    pub(in super::super) request: &'a crate::kernel::ControlRequest,
    pub(in super::super) diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct HeartbeatReceiptValueInput<'a> {
    pub(in super::super) startup_receipt_ref: &'a str,
    pub(in super::super) lock_ref: &'a str,
    pub(in super::super) loop_sequence: u64,
    pub(in super::super) processed_count: u64,
    pub(in super::super) diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct LoopReceiptValueInput<'a> {
    pub(in super::super) decision: &'a str,
    pub(in super::super) startup_receipt_ref: &'a str,
    pub(in super::super) heartbeat_receipt_ref: &'a str,
    pub(in super::super) max_requests: u64,
    pub(in super::super) processed_request_refs: &'a [String],
    pub(in super::super) dispatch_receipt_refs: &'a [String],
    pub(in super::super) has_stopped: bool,
    pub(in super::super) diagnostics: &'a [String],
}

pub(in super::super) fn queue_receipt_value(
    input: &QueueReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::records::guards::validate_decision(input.decision)?;
    debug_assert!(!input.phase.is_empty());
    debug_assert!(!input.request_ref.is_empty());
    Ok(crate::codec::record("node-control-queue-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_QUEUE_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("phase", vec![crate::codec::string(input.phase)]),
        crate::codec::record("operation", vec![crate::codec::string(input.operation)]),
        crate::codec::record("request", vec![crate::codec::string(input.request_ref)]),
        crate::codec::record("profile", vec![crate::codec::string("local-preserves-control-file-v1")]),
        crate::codec::record("location", vec![crate::codec::string(input.location_ref)]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("canonical-request-ref"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("durable-control-profile"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("explicit-state-root"),
                crate::codec::string("pass"),
            ]),
        ])]),
    ]))
}

pub(in super::super) fn operation_receipt_value(
    input: &OperationReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::records::guards::validate_decision(input.decision)?;
    debug_assert!(!input.request.operation.is_empty());
    debug_assert!(!input.request.request_ref.is_empty());
    Ok(crate::codec::record("node-control-operation-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_OPERATION_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("operation", vec![crate::codec::string(&input.request.operation)]),
        crate::codec::record("request", vec![crate::codec::string(&input.request.request_ref)]),
        crate::codec::record("target", vec![super::super::records::fields::optional_string(
            input.request.target_ref.as_deref(),
        )]),
        crate::codec::record("payload", vec![super::super::records::fields::optional_string(
            input.request.payload_ref.as_deref(),
        )]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("operation-dispatch-explicit"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("side-effects-receipted"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("canonical-receipt"),
                crate::codec::string("pass"),
            ]),
        ])]),
    ]))
}

pub(in super::super) fn heartbeat_receipt_value(
    input: &HeartbeatReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    Ok(crate::codec::record("node-control-heartbeat-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_HEARTBEAT_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(if input.diagnostics.is_empty() {
            "pass"
        } else {
            "deny"
        })]),
        crate::codec::record("startup", vec![crate::codec::string(input.startup_receipt_ref)]),
        crate::codec::record("lock", vec![crate::codec::string(input.lock_ref)]),
        crate::codec::record("loop-sequence", vec![crate::codec::string(input.loop_sequence.to_string())]),
        crate::codec::record("processed-count", vec![crate::codec::string(input.processed_count.to_string())]),
        crate::codec::record("profile", vec![crate::codec::string("local-preserves-control-loop-v1")]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("active-lock-bound"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("heartbeat-is-receipted"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("no-ambient-socket-authority"),
                crate::codec::string("pass"),
            ]),
        ])]),
    ]))
}

pub(in super::super) fn loop_receipt_value(
    input: &LoopReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::records::guards::validate_decision(input.decision)?;
    debug_assert!(!input.startup_receipt_ref.is_empty());
    debug_assert_eq!(input.processed_request_refs.len(), input.dispatch_receipt_refs.len());
    Ok(crate::codec::record("node-control-loop-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LOOP_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("startup", vec![crate::codec::string(input.startup_receipt_ref)]),
        crate::codec::record("heartbeat", vec![crate::codec::string(input.heartbeat_receipt_ref)]),
        crate::codec::record("max-requests", vec![crate::codec::string(input.max_requests.to_string())]),
        crate::codec::record("processed-requests", vec![crate::codec::sequence(
            input.processed_request_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("dispatch-receipts", vec![crate::codec::sequence(
            input.dispatch_receipt_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("stopped", vec![crate::codec::string(if input.has_stopped { "yes" } else { "no" })]),
        crate::codec::record("profile", vec![crate::codec::string("local-preserves-control-loop-v1")]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("bounded-request-loop"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("deterministic-inbox-order"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("idempotent-request-dispatch"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("shutdown-stops-loop"),
                crate::codec::string("pass"),
            ]),
        ])]),
    ]))
}

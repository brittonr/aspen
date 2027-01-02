//! Receipt values for service locks, heartbeats, supervisors, and runs.

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct SupervisorReceiptValueInput<'a> {
    pub(in super::super) decision: &'a str,
    pub(in super::super) operation: &'a str,
    pub(in super::super) startup_receipt_ref: &'a str,
    pub(in super::super) service_lock_ref: Option<&'a str>,
    pub(in super::super) supervisor_policy_ref: Option<&'a str>,
    pub(in super::super) topic: &'a str,
    pub(in super::super) diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct ServiceLockValueInput<'a> {
    pub(in super::super) startup_receipt_ref: &'a str,
    pub(in super::super) node_id: &'a str,
    pub(in super::super) topic: &'a str,
    pub(in super::super) max_ticks: u64,
    pub(in super::super) max_requests_per_tick: u64,
    pub(in super::super) service_run_ref: &'a str,
    /// Whether the root selected native service hosting when this serve run started.
    pub(in super::super) is_native_hosting_selected: bool,
}

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct ServiceHeartbeatValueInput<'a> {
    pub(in super::super) startup_receipt_ref: &'a str,
    pub(in super::super) service_lock_ref: &'a str,
    pub(in super::super) tick: u64,
    pub(in super::super) tick_interval_ms: u64,
    pub(in super::super) delivered_count: u64,
    pub(in super::super) processed_count: u64,
    pub(in super::super) diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct ServiceRunReceiptValueInput<'a> {
    pub(in super::super) decision: &'a str,
    pub(in super::super) startup_receipt_ref: &'a str,
    pub(in super::super) service_lock_ref: Option<&'a str>,
    pub(in super::super) topic: &'a str,
    pub(in super::super) max_ticks: u64,
    pub(in super::super) tick_interval_ms: u64,
    pub(in super::super) max_requests_per_tick: u64,
    pub(in super::super) ticks: u64,
    pub(in super::super) heartbeat_receipt_refs: &'a [String],
    pub(in super::super) ingress_receipt_refs: &'a [String],
    pub(in super::super) loop_receipt_refs: &'a [String],
    pub(in super::super) processed_request_refs: &'a [String],
    pub(in super::super) has_stopped: bool,
    pub(in super::super) supervisor_policy_ref: Option<&'a str>,
    pub(in super::super) supervisor_receipt_refs: &'a [String],
    pub(in super::super) diagnostics: &'a [String],
}

pub(in super::super) fn service_lock_value(
    input: &ServiceLockValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    Ok(crate::codec::record("node-control-service-lock-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_SERVICE_LOCK_SCHEMA),
        crate::codec::record("state-root", vec![crate::codec::string(
            &super::super::store::storage::state_root_profile_ref(&())?,
        )]),
        crate::codec::record("startup", vec![crate::codec::string(input.startup_receipt_ref)]),
        crate::codec::record("node", vec![crate::codec::string(input.node_id)]),
        crate::codec::record("topic", vec![crate::codec::string(input.topic)]),
        crate::codec::record("max-ticks", vec![crate::codec::string(input.max_ticks.to_string())]),
        crate::codec::record("max-requests-per-tick", vec![crate::codec::string(
            input.max_requests_per_tick.to_string(),
        )]),
        crate::codec::record("service-run", vec![crate::codec::string(input.service_run_ref)]),
        crate::codec::record("profile", vec![crate::codec::string("local-supervised-node-control-v1")]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![crate::codec::string("startup-bound"), crate::codec::string("pass")]),
            crate::codec::record("check", vec![
                crate::codec::string("single-active-service"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![crate::codec::string("bounded-ticks"), crate::codec::string("pass")]),
            crate::codec::record("check", vec![
                crate::codec::string("not-authority-token"),
                crate::codec::string("pass"),
            ]),
        ])]),
        // r[impl molten.node.unclean_run_classification]
        crate::codec::record("native-hosting", vec![crate::codec::string(if input.is_native_hosting_selected {
            "true"
        } else {
            "false"
        })]),
    ]))
}

pub(in super::super) fn service_heartbeat_receipt_value(
    input: &ServiceHeartbeatValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    Ok(crate::codec::record("node-control-service-heartbeat-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_SERVICE_HEARTBEAT_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(if input.diagnostics.is_empty() {
            "pass"
        } else {
            "deny"
        })]),
        crate::codec::record("startup", vec![crate::codec::string(input.startup_receipt_ref)]),
        crate::codec::record("service-lock", vec![crate::codec::string(input.service_lock_ref)]),
        crate::codec::record("tick", vec![crate::codec::string(input.tick.to_string())]),
        crate::codec::record("delivered-count", vec![crate::codec::string(input.delivered_count.to_string())]),
        crate::codec::record("processed-count", vec![crate::codec::string(input.processed_count.to_string())]),
        crate::codec::record("tick-interval-ms", vec![crate::codec::string(input.tick_interval_ms.to_string())]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("service-lock-bound"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![crate::codec::string("startup-bound"), crate::codec::string("pass")]),
            crate::codec::record("check", vec![crate::codec::string("monotonic-tick"), crate::codec::string("pass")]),
        ])]),
    ]))
}

pub(in super::super) fn supervisor_receipt_value(
    input: &SupervisorReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::records::guards::validate_decision(input.decision)?;
    debug_assert!(!input.operation.is_empty());
    debug_assert!(!input.startup_receipt_ref.is_empty());
    Ok(crate::codec::record("node-control-supervisor-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_SUPERVISOR_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("operation", vec![crate::codec::string(input.operation)]),
        crate::codec::record("startup", vec![crate::codec::string(input.startup_receipt_ref)]),
        crate::codec::record("service-lock", vec![super::super::records::fields::optional_string(
            input.service_lock_ref,
        )]),
        crate::codec::record("policy", vec![super::super::records::fields::optional_string(
            input.supervisor_policy_ref,
        )]),
        crate::codec::record("topic", vec![crate::codec::string(input.topic)]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("supervisor-policy-bound"),
                crate::codec::string(if input.supervisor_policy_ref.is_some() {
                    "pass"
                } else {
                    "fail"
                }),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("single-active-service"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("bounded-restart-policy"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("shutdown-drain-bound"),
                crate::codec::string("pass"),
            ]),
        ])]),
    ]))
}

fn service_run_check_sequence(input: &ServiceRunReceiptValueInput<'_>) -> preserves::IOValue {
    let has_supervisor_policy_binding =
        input.supervisor_policy_ref.is_none() || !input.supervisor_receipt_refs.is_empty();
    let pass = super::super::stamping::stamps::CheckOutcome::Pass;
    crate::codec::sequence(vec![
        super::super::stamping::stamps::receipt_check_value(
            "single-active-service",
            super::super::stamping::stamps::pass_if(input.service_lock_ref.is_some()),
        ),
        super::super::stamping::stamps::receipt_check_value("ingress-before-loop", pass),
        super::super::stamping::stamps::receipt_check_value("loop-reuse", pass),
        super::super::stamping::stamps::receipt_check_value("shutdown-stop-semantics", pass),
        super::super::stamping::stamps::receipt_check_value("bounded-ticks", pass),
        super::super::stamping::stamps::receipt_check_value(
            "supervisor-policy-bound",
            super::super::stamping::stamps::pass_if(has_supervisor_policy_binding),
        ),
    ])
}

pub(in super::super) fn service_run_receipt_value(
    input: &ServiceRunReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::records::guards::validate_decision(input.decision)?;
    debug_assert!(!input.startup_receipt_ref.is_empty());
    debug_assert!(input.ticks <= input.max_ticks);
    Ok(crate::codec::record("node-control-service-run-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_SERVICE_RUN_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("startup", vec![crate::codec::string(input.startup_receipt_ref)]),
        crate::codec::record("service-lock", vec![super::super::records::fields::optional_string(
            input.service_lock_ref,
        )]),
        crate::codec::record("topic", vec![crate::codec::string(input.topic)]),
        crate::codec::record("max-ticks", vec![crate::codec::string(input.max_ticks.to_string())]),
        crate::codec::record("max-requests-per-tick", vec![crate::codec::string(
            input.max_requests_per_tick.to_string(),
        )]),
        crate::codec::record("ticks", vec![crate::codec::string(input.ticks.to_string())]),
        crate::codec::record("heartbeats", vec![crate::codec::sequence(
            input.heartbeat_receipt_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("ingress-receipts", vec![crate::codec::sequence(
            input.ingress_receipt_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("loop-receipts", vec![crate::codec::sequence(
            input.loop_receipt_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("processed-requests", vec![crate::codec::sequence(
            input.processed_request_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("stopped", vec![crate::codec::string(if input.has_stopped { "true" } else { "false" })]),
        crate::codec::record("supervisor-policy", vec![super::super::records::fields::optional_string(
            input.supervisor_policy_ref,
        )]),
        crate::codec::record("supervisor-receipts", vec![crate::codec::sequence(
            input.supervisor_receipt_refs.iter().map(crate::codec::string).collect(),
        )]),
        // r[impl molten.node.control_service_pacing]
        crate::codec::record("tick-interval-ms", vec![crate::codec::string(input.tick_interval_ms.to_string())]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![service_run_check_sequence(input)]),
    ]))
}

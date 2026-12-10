//! Receipt values for bundle reconcile and acknowledgements.

#[derive(Debug, Clone, Copy)]
pub(super) struct LiveWorkflowBundleReconcileReceiptValueInput<'a> {
    pub(super) decision: &'a str,
    pub(super) apply_receipt_ref: &'a str,
    pub(super) bundle_ref: &'a str,
    pub(super) send_receipt_ref: Option<&'a str>,
    pub(super) ingress_receipt_ref: Option<&'a str>,
    pub(super) queue_receipt_ref: Option<&'a str>,
    pub(super) control_receipt_ref: Option<&'a str>,
    pub(super) envelope_ref: Option<&'a str>,
    pub(super) operation_ref: Option<&'a str>,
    pub(super) request_ref: Option<&'a str>,
    pub(super) diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub(super) struct LiveWorkflowBundleAckValueInput<'a> {
    pub(super) apply_receipt_value: &'a preserves::IOValue,
    pub(super) send_receipt_value: Option<&'a preserves::IOValue>,
    pub(super) ingress_receipt_value: Option<&'a preserves::IOValue>,
    pub(super) queue_receipt_value: Option<&'a preserves::IOValue>,
    pub(super) control_receipt_value: Option<&'a preserves::IOValue>,
    pub(super) reconcile_receipt_value: &'a preserves::IOValue,
    pub(super) apply_receipt_ref: &'a str,
    pub(super) send_receipt_ref: Option<&'a str>,
    pub(super) ingress_receipt_ref: Option<&'a str>,
    pub(super) queue_receipt_ref: Option<&'a str>,
    pub(super) control_receipt_ref: Option<&'a str>,
    pub(super) reconcile_receipt_ref: &'a str,
    pub(super) bundle_ref: &'a str,
    pub(super) envelope_ref: Option<&'a str>,
    pub(super) operation_ref: Option<&'a str>,
    pub(super) request_ref: Option<&'a str>,
    pub(super) receiver_decision: &'a str,
    pub(super) receiver_diagnostics: &'a [String],
    pub(super) diagnostics: &'a [String],
}

pub(super) fn live_workflow_bundle_reconcile_receipt_value(
    input: &LiveWorkflowBundleReconcileReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::guards::validate_decision(input.decision)?;
    let reconcile_status = if input.decision == "pass" { "pass" } else { "fail" };
    Ok(crate::codec::record("node-control-live-workflow-bundle-reconcile-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_WORKFLOW_BUNDLE_RECONCILE_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("apply-receipt", vec![crate::codec::string(input.apply_receipt_ref)]),
        crate::codec::record("bundle", vec![crate::codec::string(input.bundle_ref)]),
        crate::codec::record("send-receipt", vec![super::fields::optional_string(input.send_receipt_ref)]),
        crate::codec::record("ingress-receipt", vec![super::fields::optional_string(input.ingress_receipt_ref)]),
        crate::codec::record("queue-receipt", vec![super::fields::optional_string(input.queue_receipt_ref)]),
        crate::codec::record("control-receipt", vec![super::fields::optional_string(input.control_receipt_ref)]),
        crate::codec::record("envelope", vec![super::fields::optional_string(input.envelope_ref)]),
        crate::codec::record("operation", vec![super::fields::optional_string(input.operation_ref)]),
        crate::codec::record("request", vec![super::fields::optional_string(input.request_ref)]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("apply-receipt-bound"),
                crate::codec::string(reconcile_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("send-receipt-current"),
                crate::codec::string(reconcile_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("receiver-ingress-bound"),
                crate::codec::string(reconcile_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("durable-enqueue-or-deny"),
                crate::codec::string(reconcile_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("control-dispatch-bound"),
                crate::codec::string(reconcile_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("reconcile-receipt-is-not-authority"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("provenance-still-required"),
                crate::codec::string("pass"),
            ]),
        ])]),
    ]))
}

pub(super) fn live_workflow_bundle_ack_value(
    input: &LiveWorkflowBundleAckValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::guards::validate_decision(input.receiver_decision)?;
    Ok(crate::codec::record("node-control-live-workflow-bundle-ack-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_WORKFLOW_BUNDLE_ACK_SCHEMA),
        crate::codec::record("apply-receipt", vec![input.apply_receipt_value.clone()]),
        crate::codec::record("send-receipt", vec![super::fields::optional_value(input.send_receipt_value)]),
        crate::codec::record("ingress-receipt", vec![super::fields::optional_value(input.ingress_receipt_value)]),
        crate::codec::record("queue-receipt", vec![super::fields::optional_value(input.queue_receipt_value)]),
        crate::codec::record("control-receipt", vec![super::fields::optional_value(input.control_receipt_value)]),
        crate::codec::record("reconcile-receipt", vec![input.reconcile_receipt_value.clone()]),
        crate::codec::record("apply-ref", vec![crate::codec::string(input.apply_receipt_ref)]),
        crate::codec::record("send-ref", vec![super::fields::optional_string(input.send_receipt_ref)]),
        crate::codec::record("ingress-ref", vec![super::fields::optional_string(input.ingress_receipt_ref)]),
        crate::codec::record("queue-ref", vec![super::fields::optional_string(input.queue_receipt_ref)]),
        crate::codec::record("control-ref", vec![super::fields::optional_string(input.control_receipt_ref)]),
        crate::codec::record("reconcile-ref", vec![crate::codec::string(input.reconcile_receipt_ref)]),
        crate::codec::record("bundle", vec![crate::codec::string(input.bundle_ref)]),
        crate::codec::record("envelope", vec![super::fields::optional_string(input.envelope_ref)]),
        crate::codec::record("operation", vec![super::fields::optional_string(input.operation_ref)]),
        crate::codec::record("request", vec![super::fields::optional_string(input.request_ref)]),
        crate::codec::record("receiver-decision", vec![crate::codec::string(input.receiver_decision)]),
        crate::codec::record("receiver-diagnostics", vec![crate::codec::sequence(
            input.receiver_diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("ack-member-refs-bound"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("receiver-outcome-recorded"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("ack-bundle-is-not-authority"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("provenance-still-required"),
                crate::codec::string("pass"),
            ]),
        ])]),
        crate::codec::record("member-refs", vec![crate::codec::sequence(
            [
                Some(input.apply_receipt_ref),
                input.send_receipt_ref,
                input.ingress_receipt_ref,
                input.queue_receipt_ref,
                input.control_receipt_ref,
                Some(input.reconcile_receipt_ref),
            ]
            .into_iter()
            .flatten()
            .map(crate::codec::string)
            .collect(),
        )]),
    ]))
}

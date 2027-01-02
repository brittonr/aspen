//! Receipt values for bundle reconcile and acknowledgements.

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct LiveWorkflowBundleReconcileReceiptValueInput<'a> {
    pub(in super::super) decision: &'a str,
    pub(in super::super) apply_receipt_ref: &'a str,
    pub(in super::super) bundle_ref: &'a str,
    pub(in super::super) send_receipt_ref: Option<&'a str>,
    pub(in super::super) ingress_receipt_ref: Option<&'a str>,
    pub(in super::super) queue_receipt_ref: Option<&'a str>,
    pub(in super::super) control_receipt_ref: Option<&'a str>,
    pub(in super::super) envelope_ref: Option<&'a str>,
    pub(in super::super) operation_ref: Option<&'a str>,
    pub(in super::super) request_ref: Option<&'a str>,
    pub(in super::super) diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct LiveWorkflowBundleAckValueInput<'a> {
    pub(in super::super) apply_receipt_value: &'a preserves::IOValue,
    pub(in super::super) send_receipt_value: Option<&'a preserves::IOValue>,
    pub(in super::super) ingress_receipt_value: Option<&'a preserves::IOValue>,
    pub(in super::super) queue_receipt_value: Option<&'a preserves::IOValue>,
    pub(in super::super) control_receipt_value: Option<&'a preserves::IOValue>,
    pub(in super::super) reconcile_receipt_value: &'a preserves::IOValue,
    pub(in super::super) apply_receipt_ref: &'a str,
    pub(in super::super) send_receipt_ref: Option<&'a str>,
    pub(in super::super) ingress_receipt_ref: Option<&'a str>,
    pub(in super::super) queue_receipt_ref: Option<&'a str>,
    pub(in super::super) control_receipt_ref: Option<&'a str>,
    pub(in super::super) reconcile_receipt_ref: &'a str,
    pub(in super::super) bundle_ref: &'a str,
    pub(in super::super) envelope_ref: Option<&'a str>,
    pub(in super::super) operation_ref: Option<&'a str>,
    pub(in super::super) request_ref: Option<&'a str>,
    pub(in super::super) receiver_decision: &'a str,
    pub(in super::super) receiver_diagnostics: &'a [String],
    pub(in super::super) diagnostics: &'a [String],
}

pub(in super::super) fn live_workflow_bundle_reconcile_receipt_value(
    input: &LiveWorkflowBundleReconcileReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::records::guards::validate_decision(input.decision)?;
    let reconcile_status = if input.decision == "pass" { "pass" } else { "fail" };
    debug_assert!(!input.apply_receipt_ref.is_empty());
    debug_assert!(!input.bundle_ref.is_empty());
    Ok(crate::codec::record("node-control-live-workflow-bundle-reconcile-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_WORKFLOW_BUNDLE_RECONCILE_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("apply-receipt", vec![crate::codec::string(input.apply_receipt_ref)]),
        crate::codec::record("bundle", vec![crate::codec::string(input.bundle_ref)]),
        crate::codec::record("send-receipt", vec![super::super::records::fields::optional_string(
            input.send_receipt_ref,
        )]),
        crate::codec::record("ingress-receipt", vec![super::super::records::fields::optional_string(
            input.ingress_receipt_ref,
        )]),
        crate::codec::record("queue-receipt", vec![super::super::records::fields::optional_string(
            input.queue_receipt_ref,
        )]),
        crate::codec::record("control-receipt", vec![super::super::records::fields::optional_string(
            input.control_receipt_ref,
        )]),
        crate::codec::record("envelope", vec![super::super::records::fields::optional_string(input.envelope_ref)]),
        crate::codec::record("operation", vec![super::super::records::fields::optional_string(input.operation_ref)]),
        crate::codec::record("request", vec![super::super::records::fields::optional_string(input.request_ref)]),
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

pub(in super::super) fn live_workflow_bundle_ack_value(
    input: &LiveWorkflowBundleAckValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::records::guards::validate_decision(input.receiver_decision)?;
    let opt_val = super::super::records::fields::optional_value;
    let opt_str = super::super::records::fields::optional_string;
    debug_assert!(!input.apply_receipt_ref.is_empty());
    debug_assert!(!input.reconcile_receipt_ref.is_empty());
    Ok(crate::codec::record("node-control-live-workflow-bundle-ack-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_WORKFLOW_BUNDLE_ACK_SCHEMA),
        crate::codec::record("apply-receipt", vec![input.apply_receipt_value.clone()]),
        crate::codec::record("send-receipt", vec![opt_val(input.send_receipt_value)]),
        crate::codec::record("ingress-receipt", vec![opt_val(input.ingress_receipt_value)]),
        crate::codec::record("queue-receipt", vec![opt_val(input.queue_receipt_value)]),
        crate::codec::record("control-receipt", vec![opt_val(input.control_receipt_value)]),
        crate::codec::record("reconcile-receipt", vec![input.reconcile_receipt_value.clone()]),
        crate::codec::record("apply-ref", vec![crate::codec::string(input.apply_receipt_ref)]),
        crate::codec::record("send-ref", vec![opt_str(input.send_receipt_ref)]),
        crate::codec::record("ingress-ref", vec![opt_str(input.ingress_receipt_ref)]),
        crate::codec::record("queue-ref", vec![opt_str(input.queue_receipt_ref)]),
        crate::codec::record("control-ref", vec![opt_str(input.control_receipt_ref)]),
        crate::codec::record("reconcile-ref", vec![crate::codec::string(input.reconcile_receipt_ref)]),
        crate::codec::record("bundle", vec![crate::codec::string(input.bundle_ref)]),
        crate::codec::record("envelope", vec![opt_str(input.envelope_ref)]),
        crate::codec::record("operation", vec![opt_str(input.operation_ref)]),
        crate::codec::record("request", vec![opt_str(input.request_ref)]),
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

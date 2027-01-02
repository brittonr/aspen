//! Receipt values for acknowledgement export and import.

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct LiveWorkflowBundleAckExportReceiptValueInput<'a> {
    pub(in super::super) decision: &'a str,
    pub(in super::super) ack: &'a super::super::vocabulary::artifacts::ControlLiveWorkflowBundleAck,
    pub(in super::super) diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct LiveWorkflowBundleAckImportReceiptValueInput<'a> {
    pub(in super::super) decision: &'a str,
    pub(in super::super) ack: &'a super::super::vocabulary::artifacts::ControlLiveWorkflowBundleAck,
    pub(in super::super) imported_refs: &'a [String],
    pub(in super::super) diagnostics: &'a [String],
}

pub(in super::super) fn live_workflow_bundle_ack_export_receipt_value(
    input: &LiveWorkflowBundleAckExportReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::records::guards::validate_decision(input.decision)?;
    let ack_status = if input.decision == "pass" { "pass" } else { "fail" };
    debug_assert!(!input.ack.ack_ref.is_empty());
    debug_assert!(ack_status == "pass" || ack_status == "fail");
    Ok(crate::codec::record("node-control-live-workflow-bundle-ack-export-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_WORKFLOW_BUNDLE_ACK_EXPORT_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("ack", vec![crate::codec::string(&input.ack.ack_ref)]),
        crate::codec::record("bundle", vec![crate::codec::string(&input.ack.bundle_ref)]),
        crate::codec::record("apply-receipt", vec![crate::codec::string(&input.ack.apply_receipt_ref)]),
        crate::codec::record("send-receipt", vec![super::super::records::fields::optional_string(
            input.ack.send_receipt_ref.as_deref(),
        )]),
        crate::codec::record("ingress-receipt", vec![super::super::records::fields::optional_string(
            input.ack.ingress_receipt_ref.as_deref(),
        )]),
        crate::codec::record("queue-receipt", vec![super::super::records::fields::optional_string(
            input.ack.queue_receipt_ref.as_deref(),
        )]),
        crate::codec::record("control-receipt", vec![super::super::records::fields::optional_string(
            input.ack.control_receipt_ref.as_deref(),
        )]),
        crate::codec::record("reconcile-receipt", vec![crate::codec::string(&input.ack.reconcile_receipt_ref)]),
        crate::codec::record("envelope", vec![super::super::records::fields::optional_string(
            input.ack.envelope_ref.as_deref(),
        )]),
        crate::codec::record("operation", vec![super::super::records::fields::optional_string(
            input.ack.operation_ref.as_deref(),
        )]),
        crate::codec::record("request", vec![super::super::records::fields::optional_string(
            input.ack.request_ref.as_deref(),
        )]),
        crate::codec::record("receiver-decision", vec![crate::codec::string(&input.ack.receiver_decision)]),
        crate::codec::record("receiver-diagnostics", vec![crate::codec::sequence(
            input.ack.receiver_diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("ack-bundle-kind-version"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("receiver-evidence-packaged"),
                crate::codec::string(ack_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("reconcile-receipt-current"),
                crate::codec::string(ack_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("ack-export-is-not-authority"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("provenance-still-required"),
                crate::codec::string("pass"),
            ]),
        ])]),
    ]))
}

pub(in super::super) fn live_workflow_bundle_ack_import_receipt_value(
    input: &LiveWorkflowBundleAckImportReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::records::guards::validate_decision(input.decision)?;
    let ack_status = if input.decision == "pass" { "pass" } else { "fail" };
    debug_assert!(!input.ack.ack_ref.is_empty());
    debug_assert!(ack_status == "pass" || ack_status == "fail");
    Ok(crate::codec::record("node-control-live-workflow-bundle-ack-import-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_WORKFLOW_BUNDLE_ACK_IMPORT_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("state-root", vec![crate::codec::string(
            &super::super::store::storage::state_root_profile_ref(&())?,
        )]),
        crate::codec::record("ack", vec![crate::codec::string(&input.ack.ack_ref)]),
        crate::codec::record("bundle", vec![crate::codec::string(&input.ack.bundle_ref)]),
        crate::codec::record("imported", vec![crate::codec::sequence(
            input.imported_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("receiver-decision", vec![crate::codec::string(&input.ack.receiver_decision)]),
        crate::codec::record("receiver-diagnostics", vec![crate::codec::sequence(
            input.ack.receiver_diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("ack-bundle-kind-version"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("ack-member-bindings"),
                crate::codec::string(ack_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("sender-ledger-imported"),
                crate::codec::string(ack_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("ack-import-is-not-authority"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("provenance-still-required"),
                crate::codec::string("pass"),
            ]),
        ])]),
    ]))
}

//! Receipt values for bundle export and verify.

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct LiveWorkflowBundleValueInput<'a> {
    pub(in super::super) ticket: &'a super::super::access::entitlements::ControlLiveTicket,
    pub(in super::super) admission: &'a super::super::access::entitlements::ControlLivePeerAdmission,
    pub(in super::super) authority: &'a super::super::access::entitlements::ControlAuthorityGrant,
    pub(in super::super) ticket_value: &'a preserves::IOValue,
    pub(in super::super) admission_value: &'a preserves::IOValue,
    pub(in super::super) authority_value: &'a preserves::IOValue,
    pub(in super::super) receipt_values: &'a [&'a preserves::IOValue],
    pub(in super::super) diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct LiveWorkflowBundleExportReceiptValueInput<'a> {
    pub(in super::super) decision: &'a str,
    pub(in super::super) bundle: &'a super::super::vocabulary::artifacts::ControlLiveWorkflowBundle,
    pub(in super::super) diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct LiveWorkflowBundleVerifyReceiptValueInput<'a> {
    pub(in super::super) decision: &'a str,
    pub(in super::super) bundle_ref: &'a str,
    pub(in super::super) ticket_ref: Option<&'a str>,
    pub(in super::super) peer_admission_ref: Option<&'a str>,
    pub(in super::super) authority_grant_ref: Option<&'a str>,
    pub(in super::super) receipt_refs: &'a [String],
    pub(in super::super) expected: &'a super::super::wire::intake::LiveWorkflowBundleExpectedInput<'a>,
    pub(in super::super) diagnostics: &'a [String],
}

pub(in super::super) fn live_workflow_bundle_value(
    input: &LiveWorkflowBundleValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    let binding_status = if input.diagnostics.is_empty() { "pass" } else { "fail" };
    let receipt_refs = super::super::flows::exporting::live_workflow_bundle_receipt_refs(input.receipt_values)?;
    debug_assert_eq!(receipt_refs.len(), input.receipt_values.len());
    debug_assert!(!input.ticket.ticket_ref.is_empty());
    Ok(crate::codec::record("node-control-live-workflow-bundle-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_WORKFLOW_BUNDLE_SCHEMA),
        crate::codec::record("ticket", vec![(*input.ticket_value).clone()]),
        crate::codec::record("peer-admission", vec![(*input.admission_value).clone()]),
        crate::codec::record("authority-grant", vec![(*input.authority_value).clone()]),
        crate::codec::record("receipts", vec![crate::codec::sequence(
            input.receipt_values.iter().map(|value| (**value).clone()).collect(),
        )]),
        crate::codec::record("ticket-ref", vec![crate::codec::string(&input.ticket.ticket_ref)]),
        crate::codec::record("peer-admission-ref", vec![crate::codec::string(&input.admission.admission_ref)]),
        crate::codec::record("authority-grant-ref", vec![crate::codec::string(&input.authority.grant_ref)]),
        crate::codec::record("receipt-refs", vec![crate::codec::sequence(
            receipt_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("ticket-kind-version"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("peer-admission-kind-version"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("authority-grant-kind-version"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("ticket-admission-bound"),
                crate::codec::string(binding_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("authority-grant-bound"),
                crate::codec::string(binding_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("bundle-is-not-authority"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("provenance-still-required"),
                crate::codec::string("pass"),
            ]),
        ])]),
    ]))
}

pub(in super::super) fn live_workflow_bundle_export_receipt_value(
    input: &LiveWorkflowBundleExportReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::records::guards::validate_decision(input.decision)?;
    let binding_status = if input.decision == "pass" { "pass" } else { "fail" };
    debug_assert!(!input.bundle.bundle_ref.is_empty());
    debug_assert!(binding_status == "pass" || binding_status == "fail");
    Ok(crate::codec::record("node-control-live-workflow-bundle-export-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_WORKFLOW_BUNDLE_EXPORT_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("bundle", vec![crate::codec::string(&input.bundle.bundle_ref)]),
        crate::codec::record("ticket", vec![crate::codec::string(&input.bundle.ticket_ref)]),
        crate::codec::record("peer-admission", vec![crate::codec::string(&input.bundle.peer_admission_ref)]),
        crate::codec::record("authority-grant", vec![crate::codec::string(&input.bundle.authority_grant_ref)]),
        crate::codec::record("receipts", vec![crate::codec::sequence(
            input.bundle.receipt_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("bundle-kind-version"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("bundle-member-bindings"),
                crate::codec::string(binding_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("bundle-receipt-kinds"),
                crate::codec::string(binding_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("bundle-is-not-authority"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("provenance-still-required"),
                crate::codec::string("pass"),
            ]),
        ])]),
    ]))
}

pub(in super::super) fn live_workflow_bundle_verify_receipt_value(
    input: &LiveWorkflowBundleVerifyReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::records::guards::validate_decision(input.decision)?;
    let binding_status = if input.decision == "pass" { "pass" } else { "fail" };
    debug_assert!(!input.bundle_ref.is_empty());
    debug_assert!(binding_status == "pass" || binding_status == "fail");
    Ok(crate::codec::record("node-control-live-workflow-bundle-verify-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_WORKFLOW_BUNDLE_VERIFY_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("bundle", vec![crate::codec::string(input.bundle_ref)]),
        crate::codec::record("ticket", vec![super::super::records::fields::optional_string(input.ticket_ref)]),
        crate::codec::record("peer-admission", vec![super::super::records::fields::optional_string(
            input.peer_admission_ref,
        )]),
        crate::codec::record("authority-grant", vec![super::super::records::fields::optional_string(
            input.authority_grant_ref,
        )]),
        crate::codec::record("receipts", vec![crate::codec::sequence(
            input.receipt_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("expected", vec![super::super::encoding::gates::live_workflow_bundle_expected_value(
            input.expected,
        )]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("bundle-kind-version"),
                crate::codec::string(binding_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("bundle-member-bindings"),
                crate::codec::string(binding_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("bundle-receipt-kinds"),
                crate::codec::string(binding_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("expected-bindings"),
                crate::codec::string(binding_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("verify-receipt-is-not-authority"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("provenance-still-required"),
                crate::codec::string("pass"),
            ]),
        ])]),
    ]))
}

//! Receipt values for bundle export and verify.

#[derive(Debug, Clone, Copy)]
pub(super) struct LiveWorkflowBundleValueInput<'a> {
    pub(super) ticket: &'a super::entitlements::ControlLiveTicket,
    pub(super) admission: &'a super::entitlements::ControlLivePeerAdmission,
    pub(super) authority: &'a super::entitlements::ControlAuthorityGrant,
    pub(super) ticket_value: &'a preserves::IOValue,
    pub(super) admission_value: &'a preserves::IOValue,
    pub(super) authority_value: &'a preserves::IOValue,
    pub(super) receipt_values: &'a [&'a preserves::IOValue],
    pub(super) diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub(super) struct LiveWorkflowBundleExportReceiptValueInput<'a> {
    pub(super) decision: &'a str,
    pub(super) bundle: &'a super::artifacts::ControlLiveWorkflowBundle,
    pub(super) diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub(super) struct LiveWorkflowBundleVerifyReceiptValueInput<'a> {
    pub(super) decision: &'a str,
    pub(super) bundle_ref: &'a str,
    pub(super) ticket_ref: Option<&'a str>,
    pub(super) peer_admission_ref: Option<&'a str>,
    pub(super) authority_grant_ref: Option<&'a str>,
    pub(super) receipt_refs: &'a [String],
    pub(super) expected: &'a super::intake::LiveWorkflowBundleExpectedInput<'a>,
    pub(super) diagnostics: &'a [String],
}

pub(super) fn live_workflow_bundle_value(
    input: &LiveWorkflowBundleValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    let binding_status = if input.diagnostics.is_empty() { "pass" } else { "fail" };
    let receipt_refs = super::exporting::live_workflow_bundle_receipt_refs(input.receipt_values)?;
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

pub(super) fn live_workflow_bundle_export_receipt_value(
    input: &LiveWorkflowBundleExportReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::guards::validate_decision(input.decision)?;
    let binding_status = if input.decision == "pass" { "pass" } else { "fail" };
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

pub(super) fn live_workflow_bundle_verify_receipt_value(
    input: &LiveWorkflowBundleVerifyReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::guards::validate_decision(input.decision)?;
    let binding_status = if input.decision == "pass" { "pass" } else { "fail" };
    Ok(crate::codec::record("node-control-live-workflow-bundle-verify-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_WORKFLOW_BUNDLE_VERIFY_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("bundle", vec![crate::codec::string(input.bundle_ref)]),
        crate::codec::record("ticket", vec![super::fields::optional_string(input.ticket_ref)]),
        crate::codec::record("peer-admission", vec![super::fields::optional_string(input.peer_admission_ref)]),
        crate::codec::record("authority-grant", vec![super::fields::optional_string(input.authority_grant_ref)]),
        crate::codec::record("receipts", vec![crate::codec::sequence(
            input.receipt_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("expected", vec![super::gates::live_workflow_bundle_expected_value(input.expected)]),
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

//! Receipt values for bundle gate and apply.

#[derive(Debug, Clone, Copy)]
pub(super) struct LiveWorkflowBundleGateReceiptValueInput<'a> {
    pub(super) decision: &'a str,
    pub(super) bundle_ref: &'a str,
    pub(super) verify_receipt_ref: Option<&'a str>,
    pub(super) recomputed_verify_receipt_ref: &'a str,
    pub(super) ticket_ref: Option<&'a str>,
    pub(super) peer_admission_ref: Option<&'a str>,
    pub(super) authority_grant_ref: Option<&'a str>,
    pub(super) receipt_refs: &'a [String],
    pub(super) expected: &'a super::intake::LiveWorkflowBundleExpectedInput<'a>,
    pub(super) diagnostics: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub(super) struct LiveWorkflowBundleApplyReceiptValueInput<'a> {
    pub(super) decision: &'a str,
    pub(super) bundle_ref: &'a str,
    pub(super) gate_receipt_ref: Option<&'a str>,
    pub(super) recomputed_verify_receipt_ref: &'a str,
    pub(super) import_receipt_ref: Option<&'a str>,
    pub(super) imported_refs: &'a [String],
    pub(super) mode: &'a str,
    pub(super) envelope_ref: Option<&'a str>,
    pub(super) operation_ref: Option<&'a str>,
    pub(super) send_receipt_ref: Option<&'a str>,
    pub(super) topology_profile_ref: Option<&'a str>,
    pub(super) transport_profile_ref: Option<&'a str>,
    pub(super) effective_max_attempts: u64,
    pub(super) effective_join_timeout_ms: u64,
    pub(super) expected: &'a super::intake::LiveWorkflowBundleExpectedInput<'a>,
    pub(super) diagnostics: &'a [String],
}

pub(super) fn live_workflow_bundle_gate_receipt_value(
    input: &LiveWorkflowBundleGateReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::guards::validate_decision(input.decision)?;
    let gate_status = if input.decision == "pass" { "pass" } else { "fail" };
    Ok(crate::codec::record("node-control-live-workflow-bundle-gate-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_WORKFLOW_BUNDLE_GATE_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("bundle", vec![crate::codec::string(input.bundle_ref)]),
        crate::codec::record("verify-receipt", vec![super::fields::optional_string(input.verify_receipt_ref)]),
        crate::codec::record("recomputed-verify", vec![crate::codec::string(input.recomputed_verify_receipt_ref)]),
        crate::codec::record("ticket", vec![super::fields::optional_string(input.ticket_ref)]),
        crate::codec::record("peer-admission", vec![super::fields::optional_string(input.peer_admission_ref)]),
        crate::codec::record("authority-grant", vec![super::fields::optional_string(input.authority_grant_ref)]),
        crate::codec::record("receipts", vec![crate::codec::sequence(
            input.receipt_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("expected", vec![live_workflow_bundle_expected_value(input.expected)]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("bundle-verification"),
                crate::codec::string(gate_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("verify-receipt-current"),
                crate::codec::string(gate_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("expected-bindings"),
                crate::codec::string(gate_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("gate-receipt-is-not-authority"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("bundle-import-still-required"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("provenance-still-required"),
                crate::codec::string("pass"),
            ]),
        ])]),
    ]))
}

pub(super) fn live_workflow_bundle_apply_receipt_value(
    input: &LiveWorkflowBundleApplyReceiptValueInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    super::guards::validate_decision(input.decision)?;
    let apply_status = if input.decision == "pass" { "pass" } else { "fail" };
    Ok(crate::codec::record("node-control-live-workflow-bundle-apply-receipt-v1", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LIVE_WORKFLOW_BUNDLE_APPLY_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string(input.decision)]),
        crate::codec::record("state-root", vec![crate::codec::string(&super::storage::state_root_profile_ref(&())?)]),
        crate::codec::record("bundle", vec![crate::codec::string(input.bundle_ref)]),
        crate::codec::record("gate-receipt", vec![super::fields::optional_string(input.gate_receipt_ref)]),
        crate::codec::record("recomputed-verify", vec![crate::codec::string(input.recomputed_verify_receipt_ref)]),
        crate::codec::record("import-receipt", vec![super::fields::optional_string(input.import_receipt_ref)]),
        crate::codec::record("imported", vec![crate::codec::sequence(
            input.imported_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("mode", vec![crate::codec::string(input.mode)]),
        crate::codec::record("envelope", vec![super::fields::optional_string(input.envelope_ref)]),
        crate::codec::record("operation", vec![super::fields::optional_string(input.operation_ref)]),
        crate::codec::record("send-receipt", vec![super::fields::optional_string(input.send_receipt_ref)]),
        crate::codec::record("expected", vec![live_workflow_bundle_expected_value(input.expected)]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            input.diagnostics.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![
                crate::codec::string("bundle-verification"),
                crate::codec::string(apply_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("gate-receipt-current"),
                crate::codec::string(apply_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("bundle-imported"),
                crate::codec::string(apply_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("send-preflight-or-dispatch"),
                crate::codec::string(apply_status),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("apply-receipt-is-not-authority"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("provenance-still-required"),
                crate::codec::string("pass"),
            ]),
        ])]),
        super::tuning::live_profile_ref_records(input.topology_profile_ref, input.transport_profile_ref),
        super::tuning::live_effective_transport_record(input.effective_max_attempts, input.effective_join_timeout_ms),
    ]))
}

pub(super) fn live_workflow_bundle_expected_value(
    input: &super::intake::LiveWorkflowBundleExpectedInput<'_>,
) -> preserves::IOValue {
    crate::codec::record("expected", vec![crate::codec::sequence(vec![
        crate::codec::record("node", vec![super::fields::optional_string(input.expected_node)]),
        crate::codec::record("topic", vec![super::fields::optional_string(input.expected_topic)]),
        crate::codec::record("endpoint", vec![super::fields::optional_string(input.expected_endpoint)]),
        crate::codec::record("peer", vec![super::fields::optional_string(input.expected_peer)]),
        crate::codec::record("operations", vec![crate::codec::sequence(
            input.expected_operations.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("target-scope", vec![super::fields::optional_string(input.expected_target_scope)]),
        crate::codec::record("resource-scope", vec![super::fields::optional_string(input.expected_resource_scope)]),
        crate::codec::record("as-of-sequence", vec![crate::codec::string(input.as_of_sequence.to_string())]),
        crate::codec::record("as-of-epoch", vec![crate::codec::string(input.as_of_epoch.to_string())]),
    ])])
}

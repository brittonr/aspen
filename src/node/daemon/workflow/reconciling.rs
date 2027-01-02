//! Live workflow bundle reconcile and its receiver bindings.

#[derive(Debug, Clone, Copy)]
pub(in super::super) struct ReconcileArtifacts<'a> {
    pub(in super::super) apply: &'a super::super::vocabulary::artifacts::ControlLiveWorkflowBundleApplyReceipt,
    pub(in super::super) send: Option<&'a super::super::vocabulary::transits::ControlLiveSendReceipt>,
    pub(in super::super) ingress: Option<&'a super::super::vocabulary::transits::ControlIngressReceipt>,
    pub(in super::super) queue: Option<&'a super::super::vocabulary::transits::ControlQueueReceipt>,
    pub(in super::super) control: Option<&'a crate::kernel::ControlReceipt>,
}

#[derive(Debug, Clone, Copy)]
struct LiveWorkflowBundleReconcileBindings<'a> {
    send_receipt_ref: Option<&'a str>,
    ingress_receipt_ref: Option<&'a str>,
    queue_receipt_ref: Option<&'a str>,
    control_receipt_ref: Option<&'a str>,
    envelope_ref: Option<&'a str>,
    operation_ref: Option<&'a str>,
    request_ref: Option<&'a str>,
}

pub fn reconcile_control_live_workflow_bundle(
    input: &super::super::vocabulary::bundling::ControlLiveWorkflowBundleReconcileInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::artifacts::ControlLiveWorkflowBundleReconcile> {
    validate_live_workflow_bundle_reconcile_input(input)?;
    let apply =
        super::super::records::receipts::parse_control_live_workflow_bundle_apply_receipt(input.apply_receipt_value)?;
    let send = input
        .send_receipt_value
        .map(super::super::records::receipts::parse_control_live_send_receipt)
        .transpose()?;
    let ingress = input
        .ingress_receipt_value
        .map(super::super::records::receipts::parse_control_ingress_receipt)
        .transpose()?;
    let queue = input
        .queue_receipt_value
        .map(super::super::records::receipts::parse_control_queue_receipt)
        .transpose()?;
    let control = input.control_receipt_value.map(crate::kernel::parse_control_receipt).transpose()?;
    let artifacts = ReconcileArtifacts {
        apply: &apply,
        send: send.as_ref(),
        ingress: ingress.as_ref(),
        queue: queue.as_ref(),
        control: control.as_ref(),
    };
    let mut diagnostics = live_workflow_bundle_reconcile_diagnostics(input, &artifacts)?;
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let bindings = live_workflow_bundle_reconcile_bindings(&artifacts);
    let receipt_value = super::super::encoding::reconciles::live_workflow_bundle_reconcile_receipt_value(
        &super::super::encoding::reconciles::LiveWorkflowBundleReconcileReceiptValueInput {
            decision,
            apply_receipt_ref: &apply.receipt_ref,
            bundle_ref: &apply.bundle_ref,
            send_receipt_ref: bindings.send_receipt_ref,
            ingress_receipt_ref: bindings.ingress_receipt_ref,
            queue_receipt_ref: bindings.queue_receipt_ref,
            control_receipt_ref: bindings.control_receipt_ref,
            envelope_ref: bindings.envelope_ref,
            operation_ref: bindings.operation_ref,
            request_ref: bindings.request_ref,
            diagnostics: &diagnostics,
        },
    )?;
    let receipt_ref = crate::codec::canonical_hash(&receipt_value)?;
    diagnostics.shrink_to_fit();
    debug_assert!(!receipt_ref.is_empty());
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    Ok(super::super::vocabulary::artifacts::ControlLiveWorkflowBundleReconcile {
        bundle_ref: apply.bundle_ref.clone(),
        apply_receipt_ref: apply.receipt_ref.clone(),
        send_receipt_ref: bindings.send_receipt_ref.map(ToString::to_string),
        ingress_receipt_ref: bindings.ingress_receipt_ref.map(ToString::to_string),
        queue_receipt_ref: bindings.queue_receipt_ref.map(ToString::to_string),
        control_receipt_ref: bindings.control_receipt_ref.map(ToString::to_string),
        envelope_ref: bindings.envelope_ref.map(ToString::to_string),
        operation_ref: bindings.operation_ref.map(ToString::to_string),
        request_ref: bindings.request_ref.map(ToString::to_string),
        diagnostics,
        receipt_ref,
        receipt_value,
        decision: decision.to_string(),
    })
}

fn validate_live_workflow_bundle_reconcile_input(
    input: &super::super::vocabulary::bundling::ControlLiveWorkflowBundleReconcileInput<'_>,
) -> crate::failures::Result<()> {
    if let Some(reference) = input.expected_envelope_ref {
        super::super::records::guards::validate_ingress_ref(
            reference,
            crate::codec::FieldLabel("node control live workflow bundle reconcile expected envelope ref"),
        )?;
    }
    if let Some(reference) = input.expected_operation_ref {
        super::super::records::guards::validate_ingress_ref(
            reference,
            crate::codec::FieldLabel("node control live workflow bundle reconcile expected operation ref"),
        )?;
    }
    if let Some(reference) = input.expected_request_ref {
        super::super::records::guards::validate_ingress_ref(
            reference,
            crate::codec::FieldLabel("node control live workflow bundle reconcile expected request ref"),
        )?;
    }
    debug_assert!(input.expected_envelope_ref.is_none_or(|r| !r.is_empty()));
    debug_assert!(input.expected_request_ref.is_none_or(|r| !r.is_empty()));
    Ok(())
}

fn live_workflow_bundle_reconcile_diagnostics(
    input: &super::super::vocabulary::bundling::ControlLiveWorkflowBundleReconcileInput<'_>,
    artifacts: &ReconcileArtifacts<'_>,
) -> crate::failures::Result<Vec<String>> {
    let mut diagnostics = Vec::with_capacity(16);
    if artifacts.apply.decision != "pass" {
        diagnostics.push(format!(
            "node control live workflow bundle reconcile apply receipt {} decision {}",
            artifacts.apply.receipt_ref, artifacts.apply.decision
        ));
        diagnostics.extend(artifacts.apply.diagnostics.clone());
    }
    if artifacts.apply.envelope_ref.is_none() {
        diagnostics.push(
            "node control live workflow bundle reconcile apply receipt has no live envelope; rerun apply with --request"
                .to_string(),
        );
    }
    diagnostics.extend(super::super::flows::discrepancies::live_workflow_bundle_reconcile_send_diagnostics(artifacts));
    diagnostics.extend(super::super::flows::discrepancies::live_workflow_bundle_reconcile_ingress_diagnostics(
        input, artifacts,
    ));
    diagnostics.extend(super::super::flows::discrepancies::live_workflow_bundle_reconcile_queue_diagnostics(artifacts));
    diagnostics
        .extend(super::super::flows::discrepancies::live_workflow_bundle_reconcile_control_diagnostics(artifacts));
    debug_assert!(!artifacts.apply.receipt_ref.is_empty());
    debug_assert!(artifacts.apply.decision == "pass" || !diagnostics.is_empty());
    Ok(diagnostics)
}

fn live_workflow_bundle_reconcile_bindings<'a>(
    artifacts: &'a ReconcileArtifacts<'a>,
) -> LiveWorkflowBundleReconcileBindings<'a> {
    let send_receipt_ref =
        artifacts.send.map(|send| send.receipt_ref.as_str()).or(artifacts.apply.send_receipt_ref.as_deref());
    let ingress_receipt_ref = artifacts.ingress.map(|ingress| ingress.receipt_ref.as_str());
    let queue_receipt_ref = artifacts
        .queue
        .map(|queue| queue.receipt_ref.as_str())
        .or_else(|| artifacts.ingress.and_then(|ingress| ingress.queue_receipt_ref.as_deref()));
    let control_receipt_ref = artifacts.control.map(|control| control.receipt_ref.as_str());
    let envelope_ref = artifacts
        .ingress
        .map(|ingress| ingress.envelope_ref.as_str())
        .or_else(|| artifacts.send.map(|send| send.envelope_ref.as_str()))
        .or(artifacts.apply.envelope_ref.as_deref());
    let operation_ref = artifacts
        .ingress
        .map(|ingress| ingress.operation_ref.as_str())
        .or(artifacts.apply.operation_ref.as_deref());
    let request_ref = artifacts
        .control
        .map(|control| control.request_ref.as_str())
        .or_else(|| artifacts.queue.map(|queue| queue.request_ref.as_str()))
        .or_else(|| artifacts.ingress.map(|ingress| ingress.request_ref.as_str()));
    debug_assert!(send_receipt_ref.is_none_or(|r| !r.is_empty()));
    debug_assert!(envelope_ref.is_none_or(|r| !r.is_empty()));
    LiveWorkflowBundleReconcileBindings {
        send_receipt_ref,
        ingress_receipt_ref,
        queue_receipt_ref,
        control_receipt_ref,
        envelope_ref,
        operation_ref,
        request_ref,
    }
}

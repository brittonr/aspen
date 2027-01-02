//! Reconcile diagnostics for send, ingress, queue, and control receipts.

pub(in super::super) fn live_workflow_bundle_reconcile_send_diagnostics(
    artifacts: &super::super::flows::reconciling::ReconcileArtifacts<'_>,
) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(4);
    match (&artifacts.apply.send_receipt_ref, artifacts.send) {
        (Some(expected), Some(send)) => {
            if send.receipt_ref != *expected {
                diagnostics.push(format!(
                    "node control live workflow bundle reconcile send receipt {} does not match apply {}",
                    send.receipt_ref, expected
                ));
            }
        }
        (Some(expected), None) => diagnostics.push(format!(
            "node control live workflow bundle reconcile requires send receipt {expected} from apply receipt"
        )),
        (None, Some(_)) => {}
        (None, None) => {}
    }
    if let Some(send) = artifacts.send {
        if send.decision != "pass" {
            diagnostics.push(format!(
                "node control live workflow bundle reconcile send receipt {} decision {}",
                send.receipt_ref, send.decision
            ));
            diagnostics.extend(send.diagnostics.clone());
        }
        if let Some(envelope_ref) = artifacts.apply.envelope_ref.as_ref()
            && send.envelope_ref != *envelope_ref
        {
            diagnostics.push(format!(
                "node control live workflow bundle reconcile send envelope {} does not match apply {}",
                send.envelope_ref, envelope_ref
            ));
        }
    }
    debug_assert!(!artifacts.apply.receipt_ref.is_empty());
    debug_assert!(artifacts.apply.send_receipt_ref.is_none() || artifacts.send.is_some() || !diagnostics.is_empty());
    diagnostics
}

struct ReceiverRefCheck<'a> {
    kind: &'a str,
    actual: &'a str,
    expected: Option<&'a str>,
    source: &'a str,
}

fn receiver_ref_note(check: ReceiverRefCheck<'_>) -> Option<String> {
    let expected = check.expected?;
    if check.actual == expected {
        None
    } else {
        Some(format!(
            "node control live workflow bundle reconcile receiver {} {} does not match {} {expected}",
            check.kind, check.actual, check.source
        ))
    }
}

pub(in super::super) fn live_workflow_bundle_reconcile_ingress_diagnostics(
    input: &super::super::vocabulary::bundling::ControlLiveWorkflowBundleReconcileInput<'_>,
    artifacts: &super::super::flows::reconciling::ReconcileArtifacts<'_>,
) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(8);
    let Some(ingress) = artifacts.ingress else {
        diagnostics.push(
            "node control live workflow bundle reconcile requires receiver ingress receipt for the live envelope"
                .to_string(),
        );
        return diagnostics;
    };
    if ingress.decision != "pass" {
        diagnostics.push(format!(
            "node control live workflow bundle reconcile receiver ingress receipt {} decision {}",
            ingress.receipt_ref, ingress.decision
        ));
        diagnostics.extend(ingress.diagnostics.clone());
    }
    let checks = [
        ReceiverRefCheck {
            kind: "envelope",
            actual: &ingress.envelope_ref,
            expected: input.expected_envelope_ref,
            source: "expected",
        },
        ReceiverRefCheck {
            kind: "envelope",
            actual: &ingress.envelope_ref,
            expected: artifacts.apply.envelope_ref.as_deref(),
            source: "apply",
        },
        ReceiverRefCheck {
            kind: "envelope",
            actual: &ingress.envelope_ref,
            expected: artifacts.send.map(|send| send.envelope_ref.as_str()),
            source: "send",
        },
        ReceiverRefCheck {
            kind: "operation",
            actual: &ingress.operation_ref,
            expected: input.expected_operation_ref,
            source: "expected",
        },
        ReceiverRefCheck {
            kind: "operation",
            actual: &ingress.operation_ref,
            expected: artifacts.apply.operation_ref.as_deref(),
            source: "apply",
        },
        ReceiverRefCheck {
            kind: "request",
            actual: &ingress.request_ref,
            expected: input.expected_request_ref,
            source: "expected",
        },
    ];
    for check in checks {
        if let Some(note) = receiver_ref_note(check) {
            diagnostics.push(note);
        }
    }
    if ingress.decision == "pass" && ingress.queue_receipt_ref.is_none() {
        diagnostics.push(
            "node control live workflow bundle reconcile receiver ingress passed without durable queue receipt"
                .to_string(),
        );
    }
    debug_assert!(!ingress.receipt_ref.is_empty());
    debug_assert!(ingress.decision == "pass" || !diagnostics.is_empty());
    diagnostics
}

pub(in super::super) fn live_workflow_bundle_reconcile_queue_diagnostics(
    artifacts: &super::super::flows::reconciling::ReconcileArtifacts<'_>,
) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(4);
    if let Some(queue) = artifacts.queue {
        if queue.decision != "pass" {
            diagnostics.push(format!(
                "node control live workflow bundle reconcile queue receipt {} decision {}",
                queue.receipt_ref, queue.decision
            ));
            diagnostics.extend(queue.diagnostics.clone());
        }
        if let Some(ingress) = artifacts.ingress {
            if let Some(expected) = ingress.queue_receipt_ref.as_ref()
                && queue.receipt_ref != *expected
            {
                diagnostics.push(format!(
                    "node control live workflow bundle reconcile queue receipt {} does not match ingress {}",
                    queue.receipt_ref, expected
                ));
            }
            if queue.request_ref != ingress.request_ref {
                diagnostics.push(format!(
                    "node control live workflow bundle reconcile queue request {} does not match ingress {}",
                    queue.request_ref, ingress.request_ref
                ));
            }
        }
    }
    debug_assert!(artifacts.queue.is_none_or(|q| !q.receipt_ref.is_empty()));
    debug_assert!(artifacts.queue.is_none_or(|q| q.decision == "pass" || !diagnostics.is_empty()));
    diagnostics
}

pub(in super::super) fn live_workflow_bundle_reconcile_control_diagnostics(
    artifacts: &super::super::flows::reconciling::ReconcileArtifacts<'_>,
) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(4);
    if let Some(control) = artifacts.control {
        if control.decision != "pass" {
            diagnostics.push(format!(
                "node control live workflow bundle reconcile receiver control receipt {} decision {}",
                control.receipt_ref, control.decision
            ));
            diagnostics.extend(control.diagnostics.clone());
        }
        if let Some(ingress) = artifacts.ingress
            && control.request_ref != ingress.request_ref
        {
            diagnostics.push(format!(
                "node control live workflow bundle reconcile control request {} does not match ingress {}",
                control.request_ref, ingress.request_ref
            ));
        }
    }
    debug_assert!(artifacts.control.is_none_or(|c| !c.receipt_ref.is_empty()));
    debug_assert!(artifacts.control.is_none_or(|c| c.decision == "pass" || !diagnostics.is_empty()));
    diagnostics
}

//! Logical state-root paths for control receipts and envelopes.

pub(in super::super) struct NodeLeaf<'a> {
    pub(in super::super) base: &'a str,
    pub(in super::super) leaf: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub(in super::super) enum IngressReceiptPhase {
    Publish,
    Deliver,
}

impl IngressReceiptPhase {
    const fn suffix(self) -> &'static str {
        match self {
            Self::Publish => "publish.receipt",
            Self::Deliver => "deliver.receipt",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub(in super::super) enum LiveTransportReceiptOp {
    Send,
    Receive,
}

impl LiveTransportReceiptOp {
    const fn suffix(self) -> &'static str {
        match self {
            Self::Send => "live-send.receipt",
            Self::Receive => "live-receive.receipt",
        }
    }
}

pub(in super::super) fn node_leaf_path(
    target: NodeLeaf<'_>,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    super::super::store::storage::fixed_node_path(target.base)?.join_segment(target.leaf)
}

pub(in super::super) fn control_inbox_entry_name(request_ref: &str) -> String {
    format!("{}.preserves", ref_file_stem(request_ref))
}

pub(in super::super) fn control_inbox_path(
    request_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    node_leaf_path(NodeLeaf {
        base: super::super::vocabulary::settings::CONTROL_INBOX_DIR,
        leaf: &control_inbox_entry_name(request_ref),
    })
}

pub(in super::super) fn queue_receipt_path(
    request_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(RefLeaf {
        base: super::super::vocabulary::settings::CONTROL_INBOX_DIR,
        value_ref: request_ref,
        suffix: "queue-receipt",
    })
}

pub(in super::super) fn dispatch_receipt_path(
    request_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(RefLeaf {
        base: super::super::vocabulary::settings::CONTROL_OUTBOX_DIR,
        value_ref: request_ref,
        suffix: "dispatch-receipt",
    })
}

pub(in super::super) fn control_outbox_request_path(
    request_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(RefLeaf {
        base: super::super::vocabulary::settings::CONTROL_OUTBOX_DIR,
        value_ref: request_ref,
        suffix: "request",
    })
}

pub(in super::super) fn control_outbox_receipt_path(
    request_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(RefLeaf {
        base: super::super::vocabulary::settings::CONTROL_OUTBOX_DIR,
        value_ref: request_ref,
        suffix: "control-receipt",
    })
}

pub(in super::super) fn control_operation_receipt_path(
    request_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(RefLeaf {
        base: super::super::vocabulary::settings::CONTROL_OUTBOX_DIR,
        value_ref: request_ref,
        suffix: "operation-receipt",
    })
}

pub(in super::super) fn control_operation_subreceipt_path(
    request_ref: &str,
    label: crate::codec::FieldLabel<'_>,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(RefLeaf {
        base: super::super::vocabulary::settings::CONTROL_OUTBOX_DIR,
        value_ref: request_ref,
        suffix: label.as_str(),
    })
}

pub(in super::super) fn control_heartbeat_receipt_path(
    heartbeat_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(RefLeaf {
        base: super::super::vocabulary::settings::CONTROL_OUTBOX_DIR,
        value_ref: heartbeat_ref,
        suffix: "heartbeat-receipt",
    })
}

pub(in super::super) fn control_loop_receipt_path(
    loop_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(RefLeaf {
        base: super::super::vocabulary::settings::CONTROL_OUTBOX_DIR,
        value_ref: loop_ref,
        suffix: "loop-receipt",
    })
}

pub(in super::super) fn control_service_heartbeat_path(
    heartbeat_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(RefLeaf {
        base: super::super::vocabulary::settings::CONTROL_SERVICE_DIR,
        value_ref: heartbeat_ref,
        suffix: "service-heartbeat",
    })
}

pub(in super::super) fn control_service_run_receipt_path(
    service_run_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(RefLeaf {
        base: super::super::vocabulary::settings::CONTROL_SERVICE_DIR,
        value_ref: service_run_ref,
        suffix: "service-run-receipt",
    })
}

pub(in super::super) fn control_supervisor_receipt_path(
    receipt_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(RefLeaf {
        base: super::super::vocabulary::settings::CONTROL_SERVICE_DIR,
        value_ref: receipt_ref,
        suffix: "supervisor-receipt",
    })
}

pub(in super::super) fn control_ingress_envelope_path(
    target: super::super::checks::delivery::IngressEnvelopeTarget<'_>,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::CONTROL_INGRESS_DIR)?
        .join_segment(target.topic)?
        .join_segment(&format!("{}.envelope.preserves", ref_file_stem(target.envelope_ref)))
}

pub(in super::super) fn control_ingress_receipt_path(
    envelope_ref: &str,
    phase: IngressReceiptPhase,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ingress_ref_receipt_path(IngressReceiptLeaf {
        value_ref: envelope_ref,
        suffix: phase.suffix(),
    })
}

pub(in super::super) fn control_live_transport_receipt_path(
    envelope_ref: &str,
    operation: LiveTransportReceiptOp,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ingress_ref_receipt_path(IngressReceiptLeaf {
        value_ref: envelope_ref,
        suffix: operation.suffix(),
    })
}

pub(in super::super) fn control_live_send_receipt_path(
    send_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ingress_ref_receipt_path(IngressReceiptLeaf {
        value_ref: send_ref,
        suffix: "live-send.receipt",
    })
}

pub(in super::super) fn control_live_send_retry_receipt_path(
    retry_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ingress_ref_receipt_path(IngressReceiptLeaf {
        value_ref: retry_ref,
        suffix: "live-send-retry.receipt",
    })
}

pub(in super::super) fn control_live_send_duplicate_receipt_path(
    duplicate_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ingress_ref_receipt_path(IngressReceiptLeaf {
        value_ref: duplicate_ref,
        suffix: "live-send-duplicate.receipt",
    })
}

pub(in super::super) fn control_live_workflow_receipt_path(
    workflow_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ingress_ref_receipt_path(IngressReceiptLeaf {
        value_ref: workflow_ref,
        suffix: "live-workflow.receipt",
    })
}

pub(in super::super) fn control_live_listener_receipt_path(
    listener_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(RefLeaf {
        base: super::super::vocabulary::settings::CONTROL_SERVICE_DIR,
        value_ref: listener_ref,
        suffix: "live-listener-receipt",
    })
}

pub(in super::super) fn control_authority_receipt_path(
    envelope_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ingress_ref_receipt_path(IngressReceiptLeaf {
        value_ref: envelope_ref,
        suffix: "authority-receipt",
    })
}

struct RefLeaf<'a> {
    base: &'a str,
    value_ref: &'a str,
    suffix: &'a str,
}

fn ref_leaf_path(leaf: RefLeaf<'_>) -> crate::failures::Result<crate::node_state::RelativePath> {
    node_leaf_path(NodeLeaf {
        base: leaf.base,
        leaf: &format!("{}.{}.preserves", ref_file_stem(leaf.value_ref), leaf.suffix),
    })
}

struct IngressReceiptLeaf<'a> {
    value_ref: &'a str,
    suffix: &'a str,
}

fn ingress_ref_receipt_path(leaf: IngressReceiptLeaf<'_>) -> crate::failures::Result<crate::node_state::RelativePath> {
    super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::CONTROL_INGRESS_DIR)?
        .join("receipts")?
        .join_segment(&format!("{}.{}.preserves", ref_file_stem(leaf.value_ref), leaf.suffix))
}

pub(in super::super) fn ref_file_stem(value_ref: &str) -> String {
    value_ref.replace(':', "-")
}

//! Logical state-root paths for control receipts and envelopes.

pub(in super::super) fn node_leaf_path(
    base: &str,
    leaf: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    super::super::state::storage::fixed_node_path(base)?.join_segment(leaf)
}

pub(in super::super) fn control_inbox_entry_name(request_ref: &str) -> String {
    format!("{}.preserves", ref_file_stem(request_ref))
}

pub(in super::super) fn control_inbox_path(
    request_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    node_leaf_path(super::super::vocabulary::settings::CONTROL_INBOX_DIR, &control_inbox_entry_name(request_ref))
}

pub(in super::super) fn queue_receipt_path(
    request_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(super::super::vocabulary::settings::CONTROL_INBOX_DIR, request_ref, "queue-receipt")
}

pub(in super::super) fn dispatch_receipt_path(
    request_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(super::super::vocabulary::settings::CONTROL_OUTBOX_DIR, request_ref, "dispatch-receipt")
}

pub(in super::super) fn control_outbox_request_path(
    request_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(super::super::vocabulary::settings::CONTROL_OUTBOX_DIR, request_ref, "request")
}

pub(in super::super) fn control_outbox_receipt_path(
    request_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(super::super::vocabulary::settings::CONTROL_OUTBOX_DIR, request_ref, "control-receipt")
}

pub(in super::super) fn control_operation_receipt_path(
    request_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(super::super::vocabulary::settings::CONTROL_OUTBOX_DIR, request_ref, "operation-receipt")
}

pub(in super::super) fn control_operation_subreceipt_path(
    request_ref: &str,
    label: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(super::super::vocabulary::settings::CONTROL_OUTBOX_DIR, request_ref, label)
}

pub(in super::super) fn control_heartbeat_receipt_path(
    heartbeat_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(super::super::vocabulary::settings::CONTROL_OUTBOX_DIR, heartbeat_ref, "heartbeat-receipt")
}

pub(in super::super) fn control_loop_receipt_path(
    loop_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(super::super::vocabulary::settings::CONTROL_OUTBOX_DIR, loop_ref, "loop-receipt")
}

pub(in super::super) fn control_service_heartbeat_path(
    heartbeat_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(super::super::vocabulary::settings::CONTROL_SERVICE_DIR, heartbeat_ref, "service-heartbeat")
}

pub(in super::super) fn control_service_run_receipt_path(
    service_run_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(super::super::vocabulary::settings::CONTROL_SERVICE_DIR, service_run_ref, "service-run-receipt")
}

pub(in super::super) fn control_supervisor_receipt_path(
    receipt_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(super::super::vocabulary::settings::CONTROL_SERVICE_DIR, receipt_ref, "supervisor-receipt")
}

pub(in super::super) fn control_ingress_envelope_path(
    topic: &str,
    envelope_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    super::super::state::storage::fixed_node_path(super::super::vocabulary::settings::CONTROL_INGRESS_DIR)?
        .join_segment(topic)?
        .join_segment(&format!("{}.envelope.preserves", ref_file_stem(envelope_ref)))
}

pub(in super::super) fn control_ingress_receipt_path(
    envelope_ref: &str,
    phase: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ingress_ref_receipt_path(envelope_ref, &format!("{phase}.receipt"))
}

pub(in super::super) fn control_live_transport_receipt_path(
    envelope_ref: &str,
    operation: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ingress_ref_receipt_path(envelope_ref, &format!("live-{operation}.receipt"))
}

pub(in super::super) fn control_live_send_receipt_path(
    send_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ingress_ref_receipt_path(send_ref, "live-send.receipt")
}

pub(in super::super) fn control_live_send_retry_receipt_path(
    retry_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ingress_ref_receipt_path(retry_ref, "live-send-retry.receipt")
}

pub(in super::super) fn control_live_send_duplicate_receipt_path(
    duplicate_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ingress_ref_receipt_path(duplicate_ref, "live-send-duplicate.receipt")
}

pub(in super::super) fn control_live_workflow_receipt_path(
    workflow_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ingress_ref_receipt_path(workflow_ref, "live-workflow.receipt")
}

pub(in super::super) fn control_live_listener_receipt_path(
    listener_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ref_leaf_path(super::super::vocabulary::settings::CONTROL_SERVICE_DIR, listener_ref, "live-listener-receipt")
}

pub(in super::super) fn control_authority_receipt_path(
    envelope_ref: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    ingress_ref_receipt_path(envelope_ref, "authority-receipt")
}

fn ref_leaf_path(
    base: &str,
    value_ref: &str,
    suffix: &str,
) -> crate::failures::Result<crate::node_state::RelativePath> {
    node_leaf_path(base, &format!("{}.{suffix}.preserves", ref_file_stem(value_ref)))
}

fn ingress_ref_receipt_path(value_ref: &str, suffix: &str) -> crate::failures::Result<crate::node_state::RelativePath> {
    super::super::state::storage::fixed_node_path(super::super::vocabulary::settings::CONTROL_INGRESS_DIR)?
        .join("receipts")?
        .join_segment(&format!("{}.{suffix}.preserves", ref_file_stem(value_ref)))
}

pub(in super::super) fn ref_file_stem(value_ref: &str) -> String {
    value_ref.replace(':', "-")
}

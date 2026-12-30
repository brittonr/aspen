//! Per-part protocol evidence diagnostics.

pub(in super::super) fn note_gate_part(
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    gate: &super::super::vocabulary::artifacts::ControlLiveWorkflowBundleGateReceipt,
    refs: &super::super::protocol::transcript::ReceiptRefs<'_>,
) {
    super::super::protocol::transcript::note_receipt_decision(
        diagnostics,
        "node control live workflow protocol gate",
        &gate.receipt_ref,
        &gate.decision,
        &gate.diagnostics,
    );
    super::super::protocol::transcript::note_ref_mismatch(
        diagnostics,
        "node control live workflow protocol gate bundle",
        &gate.bundle_ref,
        refs.bundle,
    );
}

pub(in super::super) fn note_apply_part(
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    apply: &super::super::vocabulary::artifacts::ControlLiveWorkflowBundleApplyReceipt,
    refs: &super::super::protocol::transcript::ReceiptRefs<'_>,
) {
    super::super::protocol::transcript::note_receipt_decision(
        diagnostics,
        "node control live workflow protocol apply",
        &apply.receipt_ref,
        &apply.decision,
        &apply.diagnostics,
    );
    super::super::protocol::transcript::note_ref_mismatch(
        diagnostics,
        "node control live workflow protocol apply bundle",
        &apply.bundle_ref,
        refs.bundle,
    );
    super::super::protocol::transcript::note_optional_ref_mismatch(
        diagnostics,
        "node control live workflow protocol apply gate",
        apply.gate_receipt_ref.as_deref(),
        refs.gate,
    );
}

pub(in super::super) fn note_reconcile_part(
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    reconcile: &super::super::vocabulary::artifacts::ControlLiveWorkflowBundleReconcileReceipt,
    refs: &super::super::protocol::transcript::ReceiptRefs<'_>,
) {
    super::super::protocol::transcript::note_receipt_decision(
        diagnostics,
        "node control live workflow protocol reconcile",
        &reconcile.receipt_ref,
        &reconcile.decision,
        &reconcile.diagnostics,
    );
    super::super::protocol::transcript::note_ref_mismatch(
        diagnostics,
        "node control live workflow protocol reconcile apply",
        &reconcile.apply_receipt_ref,
        refs.apply,
    );
    super::super::protocol::transcript::note_ref_mismatch(
        diagnostics,
        "node control live workflow protocol reconcile bundle",
        &reconcile.bundle_ref,
        refs.bundle,
    );
}

pub(in super::super) fn note_ack_part(
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    ack: &super::super::vocabulary::artifacts::ControlLiveWorkflowBundleAck,
    refs: &super::super::protocol::transcript::ReceiptRefs<'_>,
    expected: &super::super::protocol::transcript::ExpectedRefs<'_>,
) {
    if ack.receiver_decision != "pass" {
        diagnostics
            .push_item(format!("node control live workflow protocol ack receiver decision {}", ack.receiver_decision));
        diagnostics.extend_cloned_items(&ack.receiver_diagnostics);
    }
    if !ack.diagnostics.is_empty() {
        diagnostics.extend_cloned_items(&ack.diagnostics);
    }
    super::super::protocol::transcript::note_ref_mismatch(
        diagnostics,
        "node control live workflow protocol ack apply",
        &ack.apply_receipt_ref,
        refs.apply,
    );
    super::super::protocol::transcript::note_ref_mismatch(
        diagnostics,
        "node control live workflow protocol ack reconcile",
        &ack.reconcile_receipt_ref,
        refs.reconcile,
    );
    super::super::protocol::transcript::note_ref_mismatch(
        diagnostics,
        "node control live workflow protocol ack bundle",
        &ack.bundle_ref,
        refs.bundle,
    );
    super::super::protocol::transcript::note_expected_ref(
        diagnostics,
        "node control live workflow protocol ack envelope",
        ack.envelope_ref.as_deref(),
        expected.envelope,
    );
    super::super::protocol::transcript::note_expected_ref(
        diagnostics,
        "node control live workflow protocol ack operation",
        ack.operation_ref.as_deref(),
        expected.operation,
    );
    super::super::protocol::transcript::note_expected_ref(
        diagnostics,
        "node control live workflow protocol ack request",
        ack.request_ref.as_deref(),
        expected.request,
    );
}

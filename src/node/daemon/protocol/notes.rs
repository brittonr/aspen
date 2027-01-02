//! Per-part protocol evidence diagnostics.

pub(in super::super) fn note_gate_part(
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    gate: &super::super::vocabulary::artifacts::ControlLiveWorkflowBundleGateReceipt,
    refs: &super::super::wire::transcript::ReceiptRefs<'_>,
) {
    super::super::wire::transcript::note_receipt_decision(
        diagnostics,
        super::super::wire::transcript::ReceiptDecisionNote {
            label: "node control live workflow protocol gate",
            receipt_ref: &gate.receipt_ref,
            decision: &gate.decision,
            notes: &gate.diagnostics,
        },
    );
    super::super::wire::transcript::note_ref_mismatch(diagnostics, super::super::wire::transcript::RefComparison {
        label: "node control live workflow protocol gate bundle",
        observed: &gate.bundle_ref,
        expected: refs.bundle,
    });
}

pub(in super::super) fn note_apply_part(
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    apply: &super::super::vocabulary::artifacts::ControlLiveWorkflowBundleApplyReceipt,
    refs: &super::super::wire::transcript::ReceiptRefs<'_>,
) {
    debug_assert!(!apply.receipt_ref.is_empty());
    debug_assert!(!refs.bundle.is_empty());
    super::super::wire::transcript::note_receipt_decision(
        diagnostics,
        super::super::wire::transcript::ReceiptDecisionNote {
            label: "node control live workflow protocol apply",
            receipt_ref: &apply.receipt_ref,
            decision: &apply.decision,
            notes: &apply.diagnostics,
        },
    );
    super::super::wire::transcript::note_ref_mismatch(diagnostics, super::super::wire::transcript::RefComparison {
        label: "node control live workflow protocol apply bundle",
        observed: &apply.bundle_ref,
        expected: refs.bundle,
    });
    super::super::wire::transcript::note_optional_ref_mismatch(
        diagnostics,
        super::super::wire::transcript::OptionalRefComparison {
            label: "node control live workflow protocol apply gate",
            observed: apply.gate_receipt_ref.as_deref(),
            expected: refs.gate,
        },
    );
}

pub(in super::super) fn note_reconcile_part(
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    reconcile: &super::super::vocabulary::artifacts::ControlLiveWorkflowBundleReconcileReceipt,
    refs: &super::super::wire::transcript::ReceiptRefs<'_>,
) {
    debug_assert!(!reconcile.receipt_ref.is_empty());
    debug_assert!(!refs.apply.is_empty());
    super::super::wire::transcript::note_receipt_decision(
        diagnostics,
        super::super::wire::transcript::ReceiptDecisionNote {
            label: "node control live workflow protocol reconcile",
            receipt_ref: &reconcile.receipt_ref,
            decision: &reconcile.decision,
            notes: &reconcile.diagnostics,
        },
    );
    super::super::wire::transcript::note_ref_mismatch(diagnostics, super::super::wire::transcript::RefComparison {
        label: "node control live workflow protocol reconcile apply",
        observed: &reconcile.apply_receipt_ref,
        expected: refs.apply,
    });
    super::super::wire::transcript::note_ref_mismatch(diagnostics, super::super::wire::transcript::RefComparison {
        label: "node control live workflow protocol reconcile bundle",
        observed: &reconcile.bundle_ref,
        expected: refs.bundle,
    });
}

pub(in super::super) fn note_ack_part(
    diagnostics: &mut impl crate::bounded::VecSink<String>,
    ack: &super::super::vocabulary::artifacts::ControlLiveWorkflowBundleAck,
    refs: &super::super::wire::transcript::ReceiptRefs<'_>,
    expected: &super::super::wire::transcript::ExpectedRefs<'_>,
) {
    debug_assert!(!ack.apply_receipt_ref.is_empty());
    debug_assert!(!refs.reconcile.is_empty());
    if ack.receiver_decision != "pass" {
        diagnostics
            .push_item(format!("node control live workflow protocol ack receiver decision {}", ack.receiver_decision));
        diagnostics.extend_cloned_items(&ack.receiver_diagnostics);
    }
    if !ack.diagnostics.is_empty() {
        diagnostics.extend_cloned_items(&ack.diagnostics);
    }
    super::super::wire::transcript::note_ref_mismatch(diagnostics, super::super::wire::transcript::RefComparison {
        label: "node control live workflow protocol ack apply",
        observed: &ack.apply_receipt_ref,
        expected: refs.apply,
    });
    super::super::wire::transcript::note_ref_mismatch(diagnostics, super::super::wire::transcript::RefComparison {
        label: "node control live workflow protocol ack reconcile",
        observed: &ack.reconcile_receipt_ref,
        expected: refs.reconcile,
    });
    super::super::wire::transcript::note_ref_mismatch(diagnostics, super::super::wire::transcript::RefComparison {
        label: "node control live workflow protocol ack bundle",
        observed: &ack.bundle_ref,
        expected: refs.bundle,
    });
    super::super::wire::transcript::note_expected_ref(
        diagnostics,
        "node control live workflow protocol ack envelope",
        ack.envelope_ref.as_deref(),
        expected.envelope,
    );
    super::super::wire::transcript::note_expected_ref(
        diagnostics,
        "node control live workflow protocol ack operation",
        ack.operation_ref.as_deref(),
        expected.operation,
    );
    super::super::wire::transcript::note_expected_ref(
        diagnostics,
        "node control live workflow protocol ack request",
        ack.request_ref.as_deref(),
        expected.request,
    );
}

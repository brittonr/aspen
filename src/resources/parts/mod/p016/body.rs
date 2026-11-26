
// ---------------------------------------------------------------------------
// Preserves encoding helpers
// ---------------------------------------------------------------------------

pub fn reconcile_receipt_to_value(receipt: &ReconcileReceipt) -> IoValue {
    record("reconcile-receipt-v1", vec![
        string(&receipt.resource_ref),
        u64_value(receipt.generation),
        string(&receipt.plan_ref),
        refs_sequence(&receipt.admission_refs),
        refs_sequence(&receipt.effect_refs),
        optional_ref_value(receipt.status_update_ref.as_deref()),
        optional_ref_value(receipt.canonical_ref.as_deref()),
    ])
}

//! Canonical Preserves receipt encoders for zero-trust rollout phase transitions.

use super::*;

pub(super) struct TransitionReceiptInput<'a> {
    pub policy: &'a ZeroTrustRolloutPolicy,
    pub from_phase: RolloutPhase,
    pub to_phase: RolloutPhase,
    pub soak_receipt_ref: Option<alloc::string::String>,
    pub waiver_or_rollback_witness_ref: Option<alloc::string::String>,
    pub break_glass_drill_witness_ref: Option<alloc::string::String>,
    pub transitioned_at_secs: u64,
}

pub(super) fn build_transition_receipt(input: TransitionReceiptInput<'_>) -> RolloutTransitionReceipt {
    let TransitionReceiptInput {
        policy,
        from_phase,
        to_phase,
        soak_receipt_ref,
        waiver_or_rollback_witness_ref,
        break_glass_drill_witness_ref,
        transitioned_at_secs,
    } = input;
    let value = molten_preserves_core::build::record("zero-trust-rollout-transition-receipt-v1", alloc::vec![
        molten_preserves_core::build::string(ROLLOUT_TRANSITION_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("cohort-id", alloc::vec![molten_preserves_core::build::string(
            &policy.cohort_id
        )]),
        molten_preserves_core::build::record("target-generation", alloc::vec![
            molten_preserves_core::build::u64_value(policy.target_generation)
        ]),
        molten_preserves_core::build::record("from-phase", alloc::vec![molten_preserves_core::build::string(
            from_phase.as_str()
        )]),
        molten_preserves_core::build::record("to-phase", alloc::vec![molten_preserves_core::build::string(
            to_phase.as_str()
        )]),
        optional_text_field("soak-receipt-ref", soak_receipt_ref.as_deref()),
        optional_text_field("waiver-or-rollback-witness-ref", waiver_or_rollback_witness_ref.as_deref()),
        optional_text_field("break-glass-drill-witness-ref", break_glass_drill_witness_ref.as_deref()),
        molten_preserves_core::build::record("transitioned-at-secs", alloc::vec![
            molten_preserves_core::build::u64_value(transitioned_at_secs)
        ]),
    ]);
    let receipt_ref = molten_preserves_core::build::canonical_hash(&value);
    debug_assert_ne!(from_phase, to_phase);
    debug_assert!(!receipt_ref.is_empty());
    RolloutTransitionReceipt {
        schema: alloc::string::String::from(ROLLOUT_TRANSITION_RECEIPT_SCHEMA),
        cohort_id: policy.cohort_id.clone(),
        target_generation: policy.target_generation,
        from_phase,
        to_phase,
        soak_receipt_ref,
        waiver_or_rollback_witness_ref,
        break_glass_drill_witness_ref,
        transitioned_at_secs,
        receipt_ref,
        value,
    }
}

fn optional_text_field(label: &'static str, value: Option<&str>) -> molten_preserves_core::model::PackedValue {
    match value {
        Some(text) => molten_preserves_core::build::record(label, alloc::vec![molten_preserves_core::build::record(
            "some",
            alloc::vec![molten_preserves_core::build::string(text)]
        )]),
        None => molten_preserves_core::build::record(label, alloc::vec![molten_preserves_core::build::record(
            "none",
            alloc::vec::Vec::new()
        )]),
    }
}

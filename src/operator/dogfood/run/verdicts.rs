use super::super::*;

/// Decision recorded by a canonical operator dogfood receipt, read through its strict parser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperatorDogfoodDecision {
    pub kind: &'static str,
    pub receipt_ref: String,
    pub decision: String,
}

// r[impl molten.evidence_gates.flake_checks_canonical_non_circular]
/// Reads the decision of a canonical decision-bearing dogfood receipt.
///
/// Gates consume this instead of rendered stdout: summaries are non-normative, so a rendered
/// `decision=pass` line can never override a receipt that records a denial.
pub fn operator_dogfood_decision(value: &IoValue) -> Result<OperatorDogfoodDecision> {
    let readback = |kind: &'static str, receipt_ref: String, decision: String| OperatorDogfoodDecision {
        kind,
        receipt_ref,
        decision,
    };
    let decision = if let Ok(report) = parse_dogfood_report(value) {
        readback("dogfood-report", report.report_ref, report.decision)
    } else if let Ok(gate) = parse_release_gate_receipt(value) {
        readback("release-gate-receipt", gate.receipt_ref, gate.decision)
    } else if let Some(fields) = value
        .collect_simple_record("deterministic-replay-verify-v1", Some(13))
        .or_else(|| value.collect_simple_record("deterministic-replay-verify-v1", Some(7)))
    {
        require_schema(&fields[0], crate::codec::DETERMINISTIC_REPLAY_VERIFY_SCHEMA, Context("replay verify"))?;
        let decision = required_string(&fields[1], "replay verify decision")?;
        readback("deterministic-replay-verify", crate::codec::canonical_hash(value)?, decision)
    } else if let Ok(receipt) = parse_nix_dogfood_verify_receipt(value) {
        readback("nix-dogfood-verify-receipt", receipt.receipt_ref, receipt.decision)
    } else if let Ok(receipt) = parse_release_evidence_bundle_verify_receipt(value) {
        readback("release-evidence-bundle-verify-receipt", receipt.receipt_ref, receipt.decision)
    } else if let Ok(receipt) = parse_release_promotion_gate_receipt(value) {
        readback("release-promotion-gate-receipt", receipt.receipt_ref, receipt.decision)
    } else if let Ok(summary) = parse_release_promotion_summary(value) {
        readback("release-promotion-summary", summary.summary_ref, summary.decision)
    } else if let Ok(receipt) = parse_release_export_verify_receipt(value) {
        readback("release-export-verify-receipt", receipt.receipt_ref, receipt.decision)
    } else {
        return Err(Failure::invalid_harness("unsupported operator dogfood artifact for decision readback"));
    };
    debug_assert!(!decision.kind.is_empty());
    debug_assert!(!decision.receipt_ref.is_empty());
    Ok(decision)
}

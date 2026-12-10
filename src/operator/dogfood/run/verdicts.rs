use super::*;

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
    if let Ok(report) = parse_dogfood_report(value) {
        return Ok(readback("dogfood-report", report.report_ref, report.decision));
    }
    if let Ok(gate) = parse_release_gate_receipt(value) {
        return Ok(readback("release-gate-receipt", gate.receipt_ref, gate.decision));
    }
    let replay = value
        .collect_simple_record("deterministic-replay-verify-v1", Some(13))
        .or_else(|| value.collect_simple_record("deterministic-replay-verify-v1", Some(7)));
    if let Some(fields) = replay {
        require_schema(&fields[0], crate::preserves_rail::DETERMINISTIC_REPLAY_VERIFY_SCHEMA, "replay verify")?;
        let decision = required_string(&fields[1], "replay verify decision")?;
        return Ok(readback("deterministic-replay-verify", crate::preserves_rail::canonical_hash(value)?, decision));
    }
    if let Ok(receipt) = parse_nix_dogfood_verify_receipt(value) {
        return Ok(readback("nix-dogfood-verify-receipt", receipt.receipt_ref, receipt.decision));
    }
    if let Ok(receipt) = parse_release_evidence_bundle_verify_receipt(value) {
        return Ok(readback("release-evidence-bundle-verify-receipt", receipt.receipt_ref, receipt.decision));
    }
    if let Ok(receipt) = parse_release_promotion_gate_receipt(value) {
        return Ok(readback("release-promotion-gate-receipt", receipt.receipt_ref, receipt.decision));
    }
    if let Ok(summary) = parse_release_promotion_summary(value) {
        return Ok(readback("release-promotion-summary", summary.summary_ref, summary.decision));
    }
    if let Ok(receipt) = parse_release_export_verify_receipt(value) {
        return Ok(readback("release-export-verify-receipt", receipt.receipt_ref, receipt.decision));
    }
    Err(MoltenError::invalid_harness("unsupported operator dogfood artifact for decision readback"))
}

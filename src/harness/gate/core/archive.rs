use super::super::*;

pub(in super::super) fn validate_sealed_report_bundle(
    report_value: &IoValue,
    bundle: &super::super::super::schema::ReproBundle,
) -> Result<()> {
    if bundle.redaction_policy_ref.is_none() || bundle.redaction_gate_ref.is_none() {
        return Err(Failure::invalid_harness("sealed report repro bundle missing redaction preflight evidence"));
    }
    let embedded_receipt_value = bundle
        .receipt_value
        .as_ref()
        .ok_or_else(|| Failure::invalid_harness("sealed report repro bundle missing embedded gate receipt"))?;
    let embedded_receipt_ref = bundle
        .gate_receipt_ref
        .as_ref()
        .ok_or_else(|| Failure::invalid_harness("sealed report repro bundle missing gate receipt ref"))?;
    let receipt = parse_receipt(embedded_receipt_value)?;
    if &receipt.receipt_ref != embedded_receipt_ref {
        return Err(Failure::invalid_harness("sealed repro bundle gate receipt ref does not match embedded receipt"));
    }
    if receipt.artifact_kind != "report" {
        return Err(Failure::invalid_harness(format!(
            "sealed repro bundle must embed a report gate receipt, got {}",
            receipt.artifact_kind
        )));
    }
    if receipt.artifact_ref != bundle.artifact_ref || receipt.report_ref != bundle.artifact_ref {
        return Err(Failure::invalid_harness("sealed repro bundle gate receipt does not bind the embedded report ref"));
    }
    let expected_report_check = check_report(report_value, "report".to_string(), None)?;
    let expected_receipt_value = receipt_value(&expected_report_check);
    let expected_receipt_ref = canonical_hash(&expected_receipt_value)?;
    let actual_receipt_ref = canonical_hash(embedded_receipt_value)?;
    if actual_receipt_ref != expected_receipt_ref {
        return Err(Failure::invalid_harness(format!(
            "sealed repro bundle embedded gate receipt does not match report: receipt hashes to {actual_receipt_ref}, expected {expected_receipt_ref}"
        )));
    }
    debug_assert_eq!(receipt.artifact_ref, bundle.artifact_ref);
    debug_assert_eq!(actual_receipt_ref, expected_receipt_ref);
    Ok(())
}

pub(in super::super) struct PassLink {
    pub(in super::super) chain: crate::lineage::ChainScope,
    pub(in super::super) producer: crate::lineage::ChainProducer,
    pub(in super::super) link_ref: String,
    pub(in super::super) link_value: IoValue,
    pub(in super::super) payload_refs: Vec<String>,
    pub(in super::super) subject_refs: Vec<String>,
    pub(in super::super) context_refs: Vec<String>,
}

pub(in super::super) struct PassPredicates {
    pub(in super::super) values: Vec<IoValue>,
    pub(in super::super) refs: Vec<String>,
    pub(in super::super) range_ref: String,
}

pub(in super::super) struct PassArtifacts {
    pub(in super::super) anchor_ref: String,
    pub(in super::super) anchor_value: IoValue,
    pub(in super::super) verify_ref: String,
    pub(in super::super) verify_value: IoValue,
    pub(in super::super) checkpoint_ref: String,
    pub(in super::super) checkpoint_value: IoValue,
}

pub(in super::super) struct Pred<'a> {
    pub(in super::super) predicate: &'a str,
    pub(in super::super) subject_refs: &'a [String],
    pub(in super::super) input_refs: &'a [String],
    pub(in super::super) context_refs: &'a [String],
    pub(in super::super) checks: &'a [crate::lineage::ChainCheck],
}

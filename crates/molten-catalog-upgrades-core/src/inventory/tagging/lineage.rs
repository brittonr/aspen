//! Provenance record, build record, build verification and receipt labels; upgrade plan and
//! receipt labels.

use molten_evidence_proof_core::origin::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::inventory::fields::*;
use crate::inventory::tagging::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The `provenance-receipt-v1` fields the labels read.
struct ReceiptHead {
    decision: String,
    operation: String,
    profile: String,
    trust_state: String,
}

/// Provenance records, build records, build verification receipts, and provenance receipts.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn provenance_labels(value: &PackedValue) -> Labels {
    if let Ok(record) = parse_record(value) {
        debug_assert!(!record.artifact_ref.is_empty());
        return Ok(Some(vec![
            "provenance:record".to_string(),
            format!("provenance-trust-state:{}", record.trust_state),
            format!("provenance-artifact:{}", record.artifact_ref),
            format!("provenance-build-records:{}", record.build_record_refs.len()),
        ]));
    }
    if let Ok(record) = parse_build_record(value) {
        debug_assert!(!record.expected_artifact_ref.is_empty());
        return Ok(Some(vec![
            "provenance:build-record".to_string(),
            format!("provenance-expected-artifact:{}", record.expected_artifact_ref),
            format!("provenance-build-sources:{}", record.source_refs.len()),
            format!("provenance-build-toolchains:{}", record.toolchain_refs.len()),
        ]));
    }
    if let Ok(receipt) = parse_build_verification_receipt(value) {
        debug_assert!(!receipt.decision.is_empty());
        return Ok(Some(vec![
            "provenance:build-verify-receipt".to_string(),
            format!("provenance-build-decision:{}", receipt.decision),
            format!("provenance-expected-artifact:{}", receipt.expected_artifact_ref),
            format!("provenance-actual-artifact:{}", receipt.actual_artifact_ref),
            format!("receipt-decision:{}", receipt.decision),
        ]));
    }
    provenance_receipt_labels(value)
}

fn provenance_receipt_labels(value: &PackedValue) -> Labels {
    if let Some(fields) = value.symbol_record_fields("provenance-receipt-v1", 10) {
        let head = receipt_head(fields)?;
        let verifications = record_sequence_len(&fields[9], "build-verifications")?;
        let extra = format!("provenance-build-verifications:{verifications}");
        return Ok(Some(head.labels(Some(extra))));
    }
    let Some(fields) = value.symbol_record_fields("provenance-receipt-v1", 9) else {
        return Ok(None);
    };
    Ok(Some(receipt_head(fields)?.labels(None)))
}

fn receipt_head(fields: &[PackedValue]) -> crate::failure::Result<ReceiptHead> {
    require_schema(
        &fields[0],
        PROVENANCE_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("provenance receipt"),
    )?;
    Ok(ReceiptHead {
        decision: record_string(&fields[1], "decision")?,
        operation: record_string(&fields[2], "operation")?,
        profile: record_string(&fields[3], "profile")?,
        trust_state: record_string(&fields[5], "trust-state")?,
    })
}

impl ReceiptHead {
    fn labels(&self, verifications: Option<String>) -> Vec<String> {
        let mut labels = vec![
            "provenance:receipt".to_string(),
            format!("provenance-decision:{}", self.decision),
            format!("provenance-operation:{}", self.operation),
            format!("provenance-profile:{}", self.profile),
            format!("provenance-trust-state:{}", self.trust_state),
        ];
        labels.extend(verifications);
        labels.push(format!("receipt-operation:{}", self.operation));
        labels.push(format!("receipt-decision:{}", self.decision));
        labels
    }
}

/// Upgrade plans and upgrade receipts.
pub fn upgrade_labels(value: &PackedValue) -> Labels {
    if let Ok(plan) = crate::migrations::parse_upgrade_plan(value) {
        return Ok(Some(vec![
            "upgrade:plan".to_string(),
            "upgrade-status:planned".to_string(),
            format!("upgrade-session:{}", plan.session_id),
        ]));
    }
    let Some(fields) = value.symbol_record_fields("upgrade-receipt-v1", 8) else {
        return Ok(None);
    };
    let decision = record_string(&fields[2], "decision")?;
    Ok(Some(vec![
        "upgrade:receipt".to_string(),
        format!("upgrade-status:{decision}"),
        format!("receipt-decision:{decision}"),
    ]))
}

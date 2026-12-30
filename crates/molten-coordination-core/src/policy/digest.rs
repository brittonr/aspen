//! One-line summaries of coordination artifacts, recognised by parsing each kind in turn.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub fn coordination_summary(value: &molten_preserves_core::model::PackedValue) -> crate::denial::Result<String> {
    if let Ok(report) = crate::tally::parse_coordination_apply_report(value) {
        return Ok(format!(
            "coordination apply report decision={} manifest={} state={} receipts={} assertions={} evidence={}",
            report.decision,
            report.manifest_ref,
            report.final_state_ref,
            report.receipt_refs.len(),
            report.assertion_refs.len(),
            report.evidence_refs.len()
        ));
    }
    if let Ok(batch) = crate::grouped::parse_coordination_batch_envelope(value) {
        return Ok(format!(
            "coordination batch envelope ref={} requests={} compare_state={} policy_refs={}",
            batch.batch_ref,
            batch.request_refs.len(),
            batch.compare_state_ref.as_deref().unwrap_or("none"),
            batch.policy_refs.len()
        ));
    }
    if let Ok(receipt) = crate::voucher::parse_coordination_receipt(value) {
        return Ok(format!(
            "coordination receipt decision={} service={} operation={} read_consistency={} request={} state={} diagnostics={}",
            receipt.decision,
            receipt.service,
            receipt.operation,
            receipt.read_consistency_mode,
            receipt.request_ref,
            receipt.state_ref,
            receipt.diagnostics.join(";")
        ));
    }
    if let Ok(request) = crate::petition::parse_coordination_request(value) {
        return Ok(format!(
            "coordination request service={} operation={} read_consistency={} key={} session={} operation_id={}",
            request.service,
            request.operation,
            request.read_consistency_mode,
            request.key,
            request.client_session,
            request.operation_id_ref
        ));
    }
    other_coordination_summary(value)
}

/// Summaries for fencing tokens, manifests, state snapshots, and status assertions.
fn other_coordination_summary(value: &molten_preserves_core::model::PackedValue) -> crate::denial::Result<String> {
    if let Ok(token) = crate::tokens::parse_fencing_token(value) {
        return Ok(format!(
            "coordination fencing token key={} owner={} token={} commit={}",
            token.key, token.owner, token.token, token.commit_receipt_ref
        ));
    }
    if let Ok(manifest) = crate::charter::parse_coordination_service_manifest(value) {
        return Ok(format!(
            "coordination manifest service={} primitives={} control_group={}",
            manifest.service_id,
            manifest.services.join(","),
            manifest.control_group_ref
        ));
    }
    if let Ok(snapshot) = crate::capture::parse_coordination_state_snapshot(value) {
        return Ok(format!(
            "coordination state {} retention_refs={}",
            snapshot.state_ref,
            snapshot.retention_refs.len()
        ));
    }
    if let Ok(assertion) = crate::projection::parse_coordination_status_assertion(value) {
        return Ok(format!(
            "coordination assertion service={} key={} read_consistency={} state={} control_plane_receipt={}",
            assertion.service,
            assertion.key,
            assertion.read_consistency_mode,
            assertion.state_ref,
            assertion.control_plane_receipt_ref
        ));
    }
    Err(crate::denial::CoordinationError::Denied("unsupported coordination artifact"))
}

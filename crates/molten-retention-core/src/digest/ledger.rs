//! Summary lines of candidate explanations, bundles, profiles, verifications, receipts, and
//! tombstones.

use molten_preserves_core::model::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(super) fn explain_text(value: &PackedValue) -> Option<String> {
    if let Ok(explain) = crate::review::survey::parse_candidate_explain(value) {
        return Some(format!(
            "retention candidate explain ref={} object={} kind={} class={} action={} subsystem={} pins={} admissions={} clearances={} plans={} applies={} executes={} audits={} receipts={} tombstones={} diagnostics={}",
            explain.explain_ref,
            explain.object_ref,
            explain.object_kind.as_deref().unwrap_or("any"),
            explain.retention_class.as_deref().unwrap_or("any"),
            explain.action.as_deref().unwrap_or("any"),
            explain.subsystem.as_deref().unwrap_or("any"),
            explain.pin_refs.len(),
            explain.admission_refs.len(),
            explain.remote_clearance_refs.len(),
            explain.gc_plan_refs.len(),
            explain.gc_apply_refs.len(),
            explain.gc_execution_refs.len(),
            explain.gc_audit_refs.len(),
            explain.retention_receipt_refs.len(),
            explain.tombstone_refs.len(),
            explain.diagnostics.join(",")
        ));
    }
    let bundle = crate::review::manifest::parse_candidate_bundle(value).ok()?;
    debug_assert!(!bundle.bundle_ref.is_empty());
    debug_assert!(!bundle.explain_ref.is_empty());
    Some(format!(
        "retention candidate bundle ref={} explain={} object={} kind={} class={} action={} subsystem={} artifacts={} plans={} applies={} executes={} audits={} receipts={} tombstones={} diagnostics={}",
        bundle.bundle_ref,
        bundle.explain_ref,
        bundle.object_ref,
        bundle.object_kind.as_deref().unwrap_or("any"),
        bundle.retention_class.as_deref().unwrap_or("any"),
        bundle.action.as_deref().unwrap_or("any"),
        bundle.subsystem.as_deref().unwrap_or("any"),
        bundle.artifact_refs.len(),
        bundle.gc_plan_refs.len(),
        bundle.gc_apply_refs.len(),
        bundle.gc_execution_refs.len(),
        bundle.gc_audit_refs.len(),
        bundle.retention_receipt_refs.len(),
        bundle.tombstone_refs.len(),
        bundle.diagnostics.join(",")
    ))
}

pub(super) fn profile_text(value: &PackedValue) -> Option<String> {
    if let Ok(profile) = crate::review::disclosure::parse_candidate_bundle_profile(value) {
        return Some(format!(
            "retention candidate bundle profile ref={} decision={} profile={} loss={} bundle={} markers={} diagnostics={}",
            profile.profile_ref,
            profile.decision,
            profile.profile,
            profile.loss_classification,
            profile.bundle_ref,
            profile.marker_refs.len(),
            profile.diagnostics.join(",")
        ));
    }
    let verify = crate::review::attest::parse_candidate_bundle_verify(value).ok()?;
    debug_assert!(!verify.verify_ref.is_empty());
    debug_assert!(!verify.bundle_ref.is_empty());
    Some(format!(
        "retention candidate bundle verify ref={} decision={} bundle={} explain={} object={} kind={} class={} action={} subsystem={} artifacts={} files={} diagnostics={}",
        verify.verify_ref,
        verify.decision,
        verify.bundle_ref,
        verify.explain_ref,
        verify.object_ref,
        verify.object_kind.as_deref().unwrap_or("any"),
        verify.retention_class.as_deref().unwrap_or("any"),
        verify.action.as_deref().unwrap_or("any"),
        verify.subsystem.as_deref().unwrap_or("any"),
        verify.artifact_refs.len(),
        verify.file_refs.len(),
        verify.diagnostics.join(",")
    ))
}

pub(super) fn stored_text(value: &PackedValue) -> Option<String> {
    if let Ok(receipt) = crate::holds::verdict::parse_receipt(value) {
        return Some(format!(
            "retention receipt ref={} decision={} action={} object={} class={} pins={} tombstone={} diagnostics={}",
            receipt.receipt_ref,
            receipt.decision,
            receipt.action,
            receipt.object_ref,
            receipt.retention_class,
            receipt.pin_refs.len(),
            receipt.tombstone_ref.as_deref().unwrap_or("none"),
            receipt.diagnostics.join(",")
        ));
    }
    let tombstone = crate::holds::verdict::parse_tombstone(value).ok()?;
    debug_assert!(!tombstone.tombstone_ref.is_empty());
    debug_assert!(!tombstone.receipt_ref.is_empty());
    Some(format!(
        "retention tombstone ref={} object={} class={} action={} receipt={}",
        tombstone.tombstone_ref,
        tombstone.object_ref,
        tombstone.retention_class,
        tombstone.action,
        tombstone.receipt_ref
    ))
}

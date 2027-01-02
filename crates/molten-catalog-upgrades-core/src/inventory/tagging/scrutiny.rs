//! Retention candidate explain/bundle/profile/verify, receipt, and tombstone labels.

use molten_preserves_core::model::*;
use molten_retention_core::holds::verdict::*;
use molten_retention_core::review::attest::*;
use molten_retention_core::review::disclosure::*;
use molten_retention_core::review::manifest::*;
use molten_retention_core::review::survey::*;

use crate::inventory::tagging::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Retention candidate explanations and bundles.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn candidate_labels(value: &PackedValue) -> Labels {
    if let Ok(explain) = parse_candidate_explain(value) {
        debug_assert!(!explain.object_ref.is_empty());
        let labels = vec![
            "retention:explain".to_string(),
            "retention-candidate:explain".to_string(),
            format!("retention-object:{}", explain.object_ref),
            format!("retention-explain-pins:{}", explain.pin_refs.len()),
            format!("retention-explain-admissions:{}", explain.admission_refs.len()),
            format!("retention-explain-clearances:{}", explain.remote_clearance_refs.len()),
            format!("retention-explain-plans:{}", explain.gc_plan_refs.len()),
            format!("retention-explain-applies:{}", explain.gc_apply_refs.len()),
            format!("retention-explain-executes:{}", explain.gc_execution_refs.len()),
            format!("retention-explain-audits:{}", explain.gc_audit_refs.len()),
        ];
        let scope = [
            &explain.object_kind,
            &explain.retention_class,
            &explain.action,
            &explain.subsystem,
        ];
        return with_candidate_scope(labels, scope.map(Option::as_deref)).map(Some);
    }
    let Ok(bundle) = parse_candidate_bundle(value) else {
        return Ok(None);
    };
    debug_assert!(!bundle.object_ref.is_empty());
    let labels = vec![
        "retention:bundle".to_string(),
        "retention-candidate:bundle".to_string(),
        format!("retention-object:{}", bundle.object_ref),
        format!("retention-bundle-artifacts:{}", bundle.artifact_refs.len()),
        format!("retention-bundle-plans:{}", bundle.gc_plan_refs.len()),
        format!("retention-bundle-applies:{}", bundle.gc_apply_refs.len()),
        format!("retention-bundle-executes:{}", bundle.gc_execution_refs.len()),
        format!("retention-bundle-audits:{}", bundle.gc_audit_refs.len()),
    ];
    let scope = [
        &bundle.object_kind,
        &bundle.retention_class,
        &bundle.action,
        &bundle.subsystem,
    ];
    with_candidate_scope(labels, scope.map(Option::as_deref)).map(Some)
}

/// Retention candidate bundle profiles and verifications, receipts, and tombstones.
pub fn retention_tail_labels(value: &PackedValue) -> Labels {
    if let Ok(profile) = parse_candidate_bundle_profile(value) {
        debug_assert!(!profile.bundle_ref.is_empty());
        return Ok(Some(vec![
            "retention:bundle-profile".to_string(),
            "retention-candidate:bundle-profile".to_string(),
            format!("retention-bundle-profile:{}", profile.profile),
            format!("retention-bundle-decision:{}", profile.decision),
            format!("retention-bundle:{}", profile.bundle_ref),
            format!("retention-bundle-markers:{}", profile.marker_refs.len()),
        ]));
    }
    if let Ok(verify) = parse_candidate_bundle_verify(value) {
        debug_assert!(!verify.bundle_ref.is_empty());
        let labels = vec![
            "retention:bundle-verify".to_string(),
            "retention-candidate:bundle-verify".to_string(),
            format!("retention-bundle-decision:{}", verify.decision),
            format!("retention-object:{}", verify.object_ref),
            format!("retention-bundle:{}", verify.bundle_ref),
            format!("retention-explain:{}", verify.explain_ref),
            format!("retention-bundle-artifacts:{}", verify.artifact_refs.len()),
            format!("retention-bundle-files:{}", verify.file_refs.len()),
        ];
        let scope = [
            &verify.object_kind,
            &verify.retention_class,
            &verify.action,
            &verify.subsystem,
        ];
        return with_candidate_scope(labels, scope.map(Option::as_deref)).map(Some);
    }
    Ok(verdict_labels(value))
}

fn verdict_labels(value: &PackedValue) -> Option<Vec<String>> {
    if let Ok(receipt) = parse_receipt(value) {
        return Some(vec![
            "retention:receipt".to_string(),
            format!("retention-decision:{}", receipt.decision),
            format!("retention-action:{}", receipt.action),
            format!("retention-object:{}", receipt.object_ref),
            format!("retention-pins:{}", receipt.pin_refs.len()),
        ]);
    }
    let tombstone = parse_tombstone(value).ok()?;
    Some(vec![
        "retention:tombstone".to_string(),
        format!("retention-action:{}", tombstone.action),
        format!("retention-object:{}", tombstone.object_ref),
        format!("retention-class:{}", tombstone.retention_class),
    ])
}

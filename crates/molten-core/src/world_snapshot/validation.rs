use super::model::*;
use super::operation::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod checks;

pub fn validate_checkpoint(descriptor: &CheckpointDescriptor, destination: &CheckpointCohort) -> CompatibilityReport {
    let mut issues = Vec::new();
    checks::validate_components(descriptor, &mut issues);
    checks::validate_cohort(descriptor, destination, &mut issues);
    if descriptor.contains_live_handle {
        issues.push(CheckpointIssue::LiveHandleCaptured);
    }
    if descriptor.synchronization.is_some() {
        issues.push(CheckpointIssue::UnexpectedSynchronization);
    }
    issues.sort();
    issues.dedup();
    CompatibilityReport {
        verdict: verdict(&issues),
        issues,
    }
}

pub fn plan_recover(
    descriptor: &CheckpointDescriptor,
    destination: &CheckpointCohort,
    current_admission: super::CurrentAdmission,
) -> Result<CheckpointRestorePlan, CompatibilityReport> {
    let mut report = validate_checkpoint(descriptor, destination);
    if current_admission != super::CurrentAdmission::Admitted {
        report.issues.push(CheckpointIssue::CurrentAdmissionDenied);
        report.verdict = CompatibilityVerdict::Unsafe;
        return Err(report);
    }
    if report.verdict != CompatibilityVerdict::Compatible {
        return Err(report);
    }
    let steps = match descriptor.class {
        CheckpointClass::Logical => vec![
            CheckpointRestoreStep::VerifyClosure,
            CheckpointRestoreStep::VerifyCohort,
            CheckpointRestoreStep::MaterializeArtifacts,
            CheckpointRestoreStep::RestoreDurableState,
            CheckpointRestoreStep::RestoreHistory,
            CheckpointRestoreStep::RestoreTasks,
            CheckpointRestoreStep::RestoreScheduler,
            CheckpointRestoreStep::RestoreTime,
            CheckpointRestoreStep::RestoreEntropy,
            CheckpointRestoreStep::RestoreEffects,
            CheckpointRestoreStep::RecreateHostHandles,
            CheckpointRestoreStep::RecheckCurrentAdmission,
            CheckpointRestoreStep::ActivateRuntime,
        ],
        CheckpointClass::Opaque => vec![
            CheckpointRestoreStep::VerifyClosure,
            CheckpointRestoreStep::VerifyCohort,
            CheckpointRestoreStep::MaterializeArtifacts,
            CheckpointRestoreStep::RestoreOpaqueMachine,
            CheckpointRestoreStep::RecreateHostHandles,
            CheckpointRestoreStep::RecheckCurrentAdmission,
            CheckpointRestoreStep::ActivateRuntime,
        ],
    };
    debug_assert_eq!(steps.first(), Some(&CheckpointRestoreStep::VerifyClosure));
    debug_assert_eq!(steps.last(), Some(&CheckpointRestoreStep::ActivateRuntime));
    Ok(CheckpointRestorePlan {
        commit_ref: descriptor.commit_ref.clone(),
        class: descriptor.class,
        steps,
        activation_permitted: true,
    })
}

pub fn admit_semantic_merge(class: CheckpointClass, root_equality: super::RootEquality) -> Result<(), CheckpointIssue> {
    if class == CheckpointClass::Opaque && root_equality != super::RootEquality::Equal {
        return Err(CheckpointIssue::OpaqueMergeDenied);
    }
    Ok(())
}

pub fn validate_clone_plan(request: &ClonePlanRequest) -> Result<(), Vec<CheckpointIssue>> {
    let mut issues = Vec::with_capacity(6);
    if request.children.is_empty() {
        issues.push(CheckpointIssue::EmptyClonePlan);
    }
    if request.children.len() > MAX_CLONE_CHILDREN {
        issues.push(CheckpointIssue::ChildBoundExceeded);
    }
    let mut overlays = alloc::collections::BTreeSet::new();
    let mut record = |issue| {
        if !issues.contains(&issue) {
            issues.push(issue);
        }
    };
    for child in &request.children {
        if child.parent_ref != request.parent_ref {
            record(CheckpointIssue::ParentMismatch);
        }
        let child_overlays = [
            &child.memory_overlay,
            &child.device_overlay,
            &child.disk_overlay,
            &child.endpoint_overlay,
        ];
        if child_overlays.iter().any(|id| id.0.is_empty()) {
            record(CheckpointIssue::PartialOverlaySet);
        }
        if child_overlays
            .iter()
            .any(|id| id.0.len() > MAX_OVERLAY_IDENTITY_BYTES || id.0.chars().any(char::is_control))
        {
            record(CheckpointIssue::InvalidOverlayIdentity);
        }
        if child_overlays.into_iter().any(|id| !overlays.insert(id.clone())) {
            record(CheckpointIssue::OverlayCollision);
        }
    }
    issues.sort();
    debug_assert!(issues.windows(2).all(|pair| pair[0] <= pair[1]));
    debug_assert!(!issues.is_empty() || overlays.len() == request.children.len().saturating_mul(4));
    if issues.is_empty() { Ok(()) } else { Err(issues) }
}

pub fn inventory_for(descriptor: &CheckpointDescriptor) -> CheckpointInventory {
    CheckpointInventory {
        class: descriptor.class,
        required: match descriptor.class {
            CheckpointClass::Logical => LOGICAL_COMPONENTS.to_vec(),
            CheckpointClass::Opaque => OPAQUE_COMPONENTS.to_vec(),
        },
        observed: descriptor.components.clone(),
    }
}

pub fn ownership_for(descriptor: &CheckpointDescriptor) -> Vec<CheckpointOwnership> {
    let mut ownership = descriptor
        .components
        .iter()
        .map(|component| CheckpointOwnership {
            component: component.kind,
            owner: component.owner,
        })
        .collect::<Vec<_>>();
    ownership.sort_by_key(|fact| fact.component);
    ownership.dedup_by_key(|fact| fact.component);
    ownership
}

pub fn validate_checkpoint_receipt(receipt: &CheckpointReceipt) -> Result<(), Vec<CheckpointIssue>> {
    let mut issues = Vec::new();
    let refs = [
        Some(receipt.descriptor_ref.as_str()),
        Some(receipt.compatibility_ref.as_str()),
        receipt.restore_plan_ref.as_deref(),
        receipt.clone_plan_ref.as_deref(),
        receipt.current_admission_ref.as_deref(),
    ];
    if refs.into_iter().flatten().any(|reference| !crate::shared::is_canonical_blake3_ref(reference)) {
        issues.push(CheckpointIssue::InvalidContentIdentity);
    }
    if receipt.issues.len() > MAX_SNAPSHOT_RECEIPT_ISSUES
        || receipt
            .issues
            .iter()
            .any(|issue| issue.len() > MAX_SNAPSHOT_ISSUE_BYTES || issue.chars().any(char::is_control))
    {
        issues.push(CheckpointIssue::ReceiptBoundExceeded);
    }
    let expected_non_claims = SNAPSHOT_NON_CLAIMS.iter().map(ToString::to_string).collect::<Vec<_>>();
    if receipt.non_claims != expected_non_claims {
        issues.push(CheckpointIssue::ReceiptNonClaimsIncomplete);
    }
    if receipt.decision == CheckpointReceiptDecision::Denied && receipt.issues.is_empty() {
        issues.push(CheckpointIssue::ReceiptBoundExceeded);
    }
    if receipt.decision != CheckpointReceiptDecision::Denied && !receipt.issues.is_empty() {
        issues.push(CheckpointIssue::ReceiptBoundExceeded);
    }
    issues.sort();
    issues.dedup();
    debug_assert!(issues.windows(2).all(|pair| pair[0] < pair[1]));
    debug_assert!(!issues.is_empty() || receipt.non_claims == expected_non_claims);
    if issues.is_empty() { Ok(()) } else { Err(issues) }
}

fn verdict(issues: &[CheckpointIssue]) -> CompatibilityVerdict {
    if issues.is_empty() {
        return CompatibilityVerdict::Compatible;
    }
    if issues.iter().any(|issue| matches!(issue, CheckpointIssue::LiveHandleCaptured)) {
        return CompatibilityVerdict::Unsafe;
    }
    if issues
        .iter()
        .any(|issue| matches!(issue, CheckpointIssue::MissingComponent(_) | CheckpointIssue::MissingCohortFact(_)))
    {
        return CompatibilityVerdict::Incomplete;
    }
    CompatibilityVerdict::Incompatible
}

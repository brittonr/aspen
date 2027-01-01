use super::model::*;
use super::operation::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub fn validate_checkpoint(descriptor: &CheckpointDescriptor, destination: &CheckpointCohort) -> CompatibilityReport {
    let mut issues = Vec::new();
    validate_components(descriptor, &mut issues);
    validate_cohort(descriptor, destination, &mut issues);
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
    if issues.is_empty() { Ok(()) } else { Err(issues) }
}

// r[impl molten.world_snapshot.logical]
fn validate_components(descriptor: &CheckpointDescriptor, issues: &mut Vec<CheckpointIssue>) {
    if descriptor.components.len() > MAX_SNAPSHOT_COMPONENTS {
        issues.push(CheckpointIssue::TooManyComponents);
    }
    let required = match descriptor.class {
        CheckpointClass::Logical => LOGICAL_COMPONENTS,
        CheckpointClass::Opaque => OPAQUE_COMPONENTS,
    };
    let mut observed = alloc::collections::BTreeSet::new();
    for component in &descriptor.components {
        if !observed.insert(component.kind) {
            issues.push(CheckpointIssue::DuplicateComponent(component.kind));
        }
        if !required.contains(&component.kind) {
            issues.push(CheckpointIssue::UnexpectedComponent(component.kind));
        }
        if component.identity.is_empty() {
            issues.push(CheckpointIssue::EmptyIdentity);
        } else if !crate::shared::is_canonical_blake3_ref(&component.identity) {
            issues.push(CheckpointIssue::InvalidContentIdentity);
        }
        let expected_owner = match (descriptor.class, component.kind) {
            (CheckpointClass::Opaque, CheckpointComponentKind::MachineDescriptor)
            | (CheckpointClass::Opaque, CheckpointComponentKind::CpuState)
            | (CheckpointClass::Opaque, CheckpointComponentKind::Memory)
            | (CheckpointClass::Opaque, CheckpointComponentKind::DeviceState)
            | (CheckpointClass::Opaque, CheckpointComponentKind::DiskState)
            | (CheckpointClass::Opaque, CheckpointComponentKind::BackendState) => ComponentOwner::ChaosControl,
            _ => ComponentOwner::Molten,
        };
        if component.owner != expected_owner {
            issues.push(CheckpointIssue::WrongOwner(component.kind));
        }
        match (component.kind.root_kind(), &component.root) {
            (Some(expected), Some(root)) if root.kind() != expected => {
                issues.push(CheckpointIssue::WrongRootKind(component.kind));
            }
            (Some(_), None) => issues.push(CheckpointIssue::MissingRoot(component.kind)),
            (None, Some(_)) => issues.push(CheckpointIssue::UnexpectedRoot(component.kind)),
            _ => {}
        }
    }
    for kind in required {
        if !observed.contains(kind) {
            issues.push(CheckpointIssue::MissingComponent(*kind));
        }
    }
}

// r[impl molten.world_snapshot.cohort]
fn validate_cohort(
    descriptor: &CheckpointDescriptor,
    destination: &CheckpointCohort,
    issues: &mut Vec<CheckpointIssue>,
) {
    if descriptor.cohort.cohort_ref != destination.cohort_ref {
        issues.push(CheckpointIssue::CohortIdentityMismatch);
    }
    if descriptor.cohort.facts.len() > MAX_COHORT_FACTS || destination.facts.len() > MAX_COHORT_FACTS {
        issues.push(CheckpointIssue::TooManyCohortFacts);
    }
    let required = match descriptor.class {
        CheckpointClass::Logical => LOGICAL_COHORT_FACTS,
        CheckpointClass::Opaque => OPAQUE_COHORT_FACTS,
    };
    let source = cohort_map(&descriptor.cohort.facts, required, issues);
    let target = cohort_map(&destination.facts, required, issues);
    for kind in required {
        match (source.get(kind), target.get(kind)) {
            (Some(left), Some(right)) if left != right => {
                issues.push(CheckpointIssue::CohortMismatch(*kind));
            }
            (Some(_), Some(_)) => {}
            _ => issues.push(CheckpointIssue::MissingCohortFact(*kind)),
        }
    }
}

fn cohort_map<'a>(
    facts: &'a [CohortFact],
    required: &[CohortFactKind],
    issues: &mut Vec<CheckpointIssue>,
) -> alloc::collections::BTreeMap<CohortFactKind, &'a str> {
    let mut values = alloc::collections::BTreeMap::new();
    for fact in facts {
        if fact.identity.is_empty() {
            issues.push(CheckpointIssue::EmptyIdentity);
        } else if !crate::shared::is_canonical_blake3_ref(&fact.identity) {
            issues.push(CheckpointIssue::InvalidContentIdentity);
        }
        if !required.contains(&fact.kind) {
            issues.push(CheckpointIssue::UnexpectedCohortFact(fact.kind));
        }
        if values.insert(fact.kind, fact.identity.as_str()).is_some() {
            issues.push(CheckpointIssue::DuplicateCohortFact(fact.kind));
        }
    }
    values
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

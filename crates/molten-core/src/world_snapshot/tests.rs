use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const DIGEST_HEX_LENGTH: usize = 64;

fn digest(byte: char) -> String {
    format!("blake3:{}", byte.to_string().repeat(DIGEST_HEX_LENGTH))
}

fn root(kind: CheckpointComponentKind, byte: char) -> Option<crate::world_commit::RevisionRootRef> {
    kind.root_kind()
        .map(|root_kind| crate::world_commit::RevisionRootRef::parse(root_kind, digest(byte)).expect("valid root"))
}

fn component(kind: CheckpointComponentKind, owner: ComponentOwner, byte: char) -> CheckpointComponent {
    CheckpointComponent {
        kind,
        identity: digest(byte),
        root: root(kind, byte),
        owner,
    }
}

fn cohort(class: CheckpointClass, byte: char) -> CheckpointCohort {
    let required = match class {
        CheckpointClass::Logical => LOGICAL_COHORT_FACTS,
        CheckpointClass::Opaque => OPAQUE_COHORT_FACTS,
    };
    CheckpointCohort {
        cohort_ref: crate::world_commit::SnapshotCohortRef::new(digest(byte)).expect("valid cohort"),
        facts: required
            .iter()
            .map(|kind| CohortFact {
                kind: *kind,
                identity: digest(byte),
            })
            .collect(),
    }
}

fn descriptor(class: CheckpointClass) -> CheckpointDescriptor {
    let required = match class {
        CheckpointClass::Logical => LOGICAL_COMPONENTS,
        CheckpointClass::Opaque => OPAQUE_COMPONENTS,
    };
    let result = CheckpointDescriptor {
        class,
        commit_ref: crate::world_commit::WorldCommitRef::new(digest('a')).expect("valid commit"),
        profile_ref: crate::world_commit::SnapshotProfileRef::new(digest('b')).expect("valid profile"),
        cohort: cohort(class, 'c'),
        components: required
            .iter()
            .map(|kind| {
                let owner = if class == CheckpointClass::Opaque
                    && matches!(
                        kind,
                        CheckpointComponentKind::MachineDescriptor
                            | CheckpointComponentKind::CpuState
                            | CheckpointComponentKind::Memory
                            | CheckpointComponentKind::DeviceState
                            | CheckpointComponentKind::DiskState
                            | CheckpointComponentKind::BackendState
                    ) {
                    ComponentOwner::ChaosControl
                } else {
                    ComponentOwner::Molten
                };
                component(*kind, owner, 'd')
            })
            .collect(),
        contains_live_handle: false,
        synchronization: None,
    };
    debug_assert_eq!(result.components.len(), required.len());
    debug_assert!(!result.contains_live_handle);
    result
}

// r[verify molten.world_snapshot.profiles]
#[test]
fn complete_logical_checkpoint_has_closed_restore_order() {
    assert_eq!(CheckpointClass::parse("logical"), Ok(CheckpointClass::Logical));
    assert_eq!(CheckpointClass::parse("mixed"), Err(CheckpointIssue::UnsupportedProfile));
    let snapshot = descriptor(CheckpointClass::Logical);
    let plan = plan_recover(&snapshot, &snapshot.cohort, CurrentAdmission::Admitted).expect("logical restore plan");
    assert_eq!(plan.class, CheckpointClass::Logical);
    assert_eq!(plan.steps.first(), Some(&CheckpointRestoreStep::VerifyClosure));
    assert_eq!(plan.steps.last(), Some(&CheckpointRestoreStep::ActivateRuntime));
    assert!(plan.activation_permitted);
}

// r[verify molten.world_snapshot.logical]
#[test]
fn missing_task_and_current_authority_fail_closed() {
    let mut snapshot = descriptor(CheckpointClass::Logical);
    snapshot.components.retain(|component| component.kind != CheckpointComponentKind::Tasks);
    let report = validate_checkpoint(&snapshot, &snapshot.cohort);
    assert_eq!(report.verdict, CompatibilityVerdict::Incomplete);
    assert!(report.issues.contains(&CheckpointIssue::MissingComponent(CheckpointComponentKind::Tasks)));

    let complete = descriptor(CheckpointClass::Logical);
    let denial = plan_recover(&complete, &complete.cohort, CurrentAdmission::Denied).expect_err("authority denial");
    assert!(denial.issues.contains(&CheckpointIssue::CurrentAdmissionDenied));
}

// r[verify molten.world_snapshot.cohort]
#[test]
fn opaque_checkpoint_requires_exact_cohort_and_rejects_live_handles() {
    let mut snapshot = descriptor(CheckpointClass::Opaque);
    let mut target = snapshot.cohort.clone();
    let architecture = target
        .facts
        .iter_mut()
        .find(|fact| fact.kind == CohortFactKind::Architecture)
        .expect("architecture fact");
    architecture.identity = digest('e');
    let report = validate_checkpoint(&snapshot, &target);
    assert_eq!(report.verdict, CompatibilityVerdict::Incompatible);
    assert!(report.issues.contains(&CheckpointIssue::CohortMismatch(CohortFactKind::Architecture)));

    snapshot.contains_live_handle = true;
    let unsafe_report = validate_checkpoint(&snapshot, &snapshot.cohort);
    assert_eq!(unsafe_report.verdict, CompatibilityVerdict::Unsafe);
}

#[test]
fn divergent_opaque_roots_never_enter_semantic_merge() {
    assert_eq!(
        admit_semantic_merge(CheckpointClass::Opaque, RootEquality::Different),
        Err(CheckpointIssue::OpaqueMergeDenied)
    );
    assert_eq!(admit_semantic_merge(CheckpointClass::Opaque, RootEquality::Equal), Ok(()));
    assert_eq!(admit_semantic_merge(CheckpointClass::Logical, RootEquality::Different), Ok(()));
}

#[test]
fn identities_are_domain_separated_and_receipts_require_non_claims() {
    let bytes = b"canonical-preserves-snapshot";
    let descriptor_ref =
        identify_checkpoint_artifact(CheckpointDigestKind::Descriptor, bytes).expect("descriptor identity");
    let receipt_ref = identify_checkpoint_artifact(CheckpointDigestKind::Receipt, bytes).expect("receipt identity");
    assert_ne!(descriptor_ref, receipt_ref);
    assert_eq!(
        descriptor_ref,
        identify_checkpoint_artifact(CheckpointDigestKind::Descriptor, bytes).expect("stable descriptor identity")
    );

    let receipt = CheckpointReceipt {
        decision: CheckpointReceiptDecision::Planned,
        descriptor_ref: digest('1'),
        compatibility_ref: digest('2'),
        restore_plan_ref: Some(digest('3')),
        clone_plan_ref: None,
        current_admission_ref: None,
        issues: Vec::new(),
        non_claims: SNAPSHOT_NON_CLAIMS.iter().map(ToString::to_string).collect(),
    };
    assert_eq!(validate_checkpoint_receipt(&receipt), Ok(()));
    let mut incomplete = receipt;
    incomplete.non_claims.pop();
    assert!(
        validate_checkpoint_receipt(&incomplete)
            .expect_err("missing non-claim")
            .contains(&CheckpointIssue::ReceiptNonClaimsIncomplete)
    );
}

#[test]
fn clone_plans_bind_parent_and_isolate_every_overlay() {
    let parent = crate::world_commit::WorldCommitRef::new(digest('f')).expect("valid parent");
    let child = CloneChild {
        parent_ref: parent.clone(),
        memory_overlay: OverlayIdentity("memory-a".into()),
        device_overlay: OverlayIdentity("device-a".into()),
        disk_overlay: OverlayIdentity("disk-a".into()),
        endpoint_overlay: OverlayIdentity("endpoint-a".into()),
    };
    let valid = ClonePlanRequest {
        parent_ref: parent.clone(),
        children: vec![child.clone()],
    };
    assert_eq!(validate_clone_plan(&valid), Ok(()));

    let conflicting = ClonePlanRequest {
        parent_ref: parent,
        children: vec![child.clone(), child],
    };
    assert!(
        validate_clone_plan(&conflicting)
            .expect_err("overlay collision")
            .contains(&CheckpointIssue::OverlayCollision)
    );
}

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

fn observed_fence(fence: EnforcedFence, enforcement: FencingEnforcement) -> FenceObservation {
    FenceObservation {
        fencing_profile: FencingProfile {
            schema: FENCING_PROFILE_SCHEMA.to_string(),
            profile_id: "observed-fence-v1".to_string(),
            profile_ref: test_ref("fencing-profile"),
            authority_ref: test_ref("assignment-authority"),
            effect_port_ref: test_ref("fenced-effect-port"),
            enforcement,
        },
        enforced_assignment_epoch: fence.assignment_epoch,
        enforced_fencing_token: fence.fencing_token,
    }
}

fn quarantine_clearance() -> QuarantineClearance {
    QuarantineClearance {
        quarantined_assignment_ref: test_ref("predecessor-assignment"),
        reconciliation_ref: test_ref("quarantine-reconciliation"),
    }
}

fn persisted_reconciliation(quarantined: &RoleAssignment) -> QuarantineReconciliation {
    QuarantineReconciliation {
        assignment_id: quarantined.assignment_id.clone(),
        quarantined_assignment_ref: test_ref("predecessor-assignment"),
        basis: QuarantineReconciliationBasis::CommittedEffect {
            intent_ref: test_ref("quarantine-intent"),
        },
        evidence_ref: test_ref("quarantine-effect"),
        reconcile_ref: test_ref("quarantine-reconciliation"),
    }
}

/// Validates `successor` over the quarantined `predecessor-assignment` slot with the given
/// evidence.
fn validate_quarantined(
    predecessor: &RoleAssignment,
    successor: &RoleAssignment,
    clearance: &QuarantineClearance,
    record: Option<&QuarantineReconciliation>,
    fence: &FenceObservation,
) -> Vec<AssignmentIssue> {
    validate_quarantined_successor(
        predecessor,
        &test_ref("predecessor-assignment"),
        successor,
        &QuarantineSuccessionEvidence {
            clearance,
            reconciliation: record,
            observed_fence: fence,
        },
    )
}

/// An active assignment, the same assignment quarantined, and a successor on another node.
fn quarantined_slot() -> (RoleAssignment, RoleAssignment, RoleAssignment) {
    let active = active_assignment();
    let quarantined =
        apply_assignment_command(&active, &command(&active, AssignmentCommandKind::Quarantine, "quarantine"))
            .expect("quarantine")
            .next;
    let successor = propose_assignment(&proposal(true)).expect("successor");
    (active, quarantined, successor)
}

// r[verify molten.fabric_membership.recoverable_pending_and_quarantined_slots]
#[test]
fn quarantined_predecessor_admits_only_a_reconciled_and_observed_fenced_successor() {
    let (_, quarantined, successor) = quarantined_slot();
    assert_eq!(quarantined.state, AssignmentState::Quarantined);
    let predecessor_ref = test_ref("predecessor-assignment");
    // The successor runs on node-b while the quarantined owner may still run on node-a.
    assert_ne!(successor.node_id, quarantined.node_id);
    let record = persisted_reconciliation(&quarantined);
    let fence = observed_fence(
        EnforcedFence {
            assignment_epoch: SUCCESSOR_EPOCH,
            fencing_token: SUCCESSOR_TOKEN,
        },
        FencingEnforcement::QuorumOrdered,
    );
    let validate = |clearance: &QuarantineClearance, record: Option<&QuarantineReconciliation>| {
        validate_quarantined(&quarantined, &successor, clearance, record, &fence)
    };

    // The released-predecessor rule alone never admits a quarantined slot.
    assert!(
        validate_assignment_successor(&quarantined, &predecessor_ref, &successor)
            .contains(&AssignmentIssue::AssignmentNotReleased(AssignmentState::Quarantined))
    );
    assert_eq!(validate(&quarantine_clearance(), Some(&record)), Vec::new());

    // A clearance citing a reconciliation the owner never persisted is denied.
    let mut fabricated = quarantine_clearance();
    fabricated.reconciliation_ref = test_ref("fabricated-reconciliation");
    assert!(validate(&fabricated, Some(&record)).contains(&AssignmentIssue::QuarantineReconciliationMismatch));
    assert!(validate(&quarantine_clearance(), None).contains(&AssignmentIssue::QuarantineReconciliationMissing));
    let mut other_assignment_record = record.clone();
    other_assignment_record.quarantined_assignment_ref = test_ref("other-quarantined-assignment");
    assert!(
        validate(&quarantine_clearance(), Some(&other_assignment_record))
            .contains(&AssignmentIssue::QuarantineReconciliationMismatch)
    );
    // A migrated legacy record must bind the quarantined assignment's own quarantine transition.
    let mut legacy = record.clone();
    legacy.basis = QuarantineReconciliationBasis::LegacyRecord {
        transition_ref: quarantined.transition_refs.last().expect("quarantine transition").clone(),
    };
    assert_eq!(validate(&quarantine_clearance(), Some(&legacy)), Vec::new());
    legacy.basis = QuarantineReconciliationBasis::LegacyRecord {
        transition_ref: test_ref("other-transition"),
    };
    assert!(
        validate(&quarantine_clearance(), Some(&legacy)).contains(&AssignmentIssue::QuarantineReconciliationMismatch)
    );
    let mut wrong_predecessor = quarantine_clearance();
    wrong_predecessor.quarantined_assignment_ref = test_ref("other-assignment");
    assert!(validate(&wrong_predecessor, Some(&record)).contains(&AssignmentIssue::QuarantineClearanceMismatch));
}

// r[verify molten.fabric_membership.recoverable_pending_and_quarantined_slots]
#[test]
fn quarantined_successor_needs_an_observed_fence_that_already_enforces_it() {
    let (active, quarantined, successor) = quarantined_slot();
    let record = persisted_reconciliation(&quarantined);
    let fence = observed_fence(
        EnforcedFence {
            assignment_epoch: SUCCESSOR_EPOCH,
            fencing_token: SUCCESSOR_TOKEN,
        },
        FencingEnforcement::QuorumOrdered,
    );

    // The observed fence, not a caller assertion, must already enforce the successor.
    let unadvanced = observed_fence(
        EnforcedFence {
            assignment_epoch: ASSIGNMENT_EPOCH,
            fencing_token: FENCING_TOKEN,
        },
        FencingEnforcement::QuorumOrdered,
    );
    assert!(
        validate_quarantined(&quarantined, &successor, &quarantine_clearance(), Some(&record), &unadvanced).contains(
            &AssignmentIssue::StaleFencingToken {
                expected: FENCING_TOKEN,
                actual: SUCCESSOR_TOKEN,
            }
        )
    );

    let mut stale_successor = successor.clone();
    stale_successor.fencing_token = FENCING_TOKEN;
    assert!(
        validate_quarantined(&quarantined, &stale_successor, &quarantine_clearance(), Some(&record), &fence)
            .iter()
            .any(|issue| matches!(issue, AssignmentIssue::StaleFencingToken { .. }))
    );
    assert!(
        validate_quarantined(&active, &successor, &quarantine_clearance(), Some(&record), &fence)
            .contains(&AssignmentIssue::AssignmentNotQuarantined(AssignmentState::Active))
    );
}

// r[verify molten.fabric_membership.recoverable_pending_and_quarantined_slots]
#[test]
fn quarantine_succession_derives_fence_strength_from_node_identities() {
    let active = active_assignment();
    let quarantined =
        apply_assignment_command(&active, &command(&active, AssignmentCommandKind::Quarantine, "quarantine"))
            .expect("quarantine")
            .next;
    let predecessor_ref = test_ref("predecessor-assignment");
    let record = persisted_reconciliation(&quarantined);
    let cross_node = propose_assignment(&proposal(true)).expect("cross-node successor");
    let mut same_node = cross_node.clone();
    same_node.node_id = quarantined.node_id.clone();
    assert_eq!(
        minimum_quarantine_succession_enforcement(&quarantined, &cross_node),
        FencingEnforcement::QuorumOrdered
    );
    assert_eq!(
        minimum_quarantine_succession_enforcement(&quarantined, &same_node),
        FencingEnforcement::NodeLocalDurable
    );
    let validate = |successor: &RoleAssignment, enforcement: FencingEnforcement| {
        validate_quarantined_successor(&quarantined, &predecessor_ref, successor, &QuarantineSuccessionEvidence {
            clearance: &quarantine_clearance(),
            reconciliation: Some(&record),
            observed_fence: &observed_fence(
                EnforcedFence {
                    assignment_epoch: SUCCESSOR_EPOCH,
                    fencing_token: SUCCESSOR_TOKEN,
                },
                enforcement,
            ),
        })
    };
    // A node-local fence cannot exclude an old owner on another node.
    assert!(validate(&cross_node, FencingEnforcement::NodeLocalDurable).contains(
        &AssignmentIssue::FencingStrengthInsufficient {
            available: FencingEnforcement::NodeLocalDurable,
            required: FencingEnforcement::QuorumOrdered,
        }
    ));
    assert!(validate(&cross_node, FencingEnforcement::ProcessLocal).contains(
        &AssignmentIssue::FencingStrengthInsufficient {
            available: FencingEnforcement::ProcessLocal,
            required: FencingEnforcement::QuorumOrdered,
        }
    ));
    assert_eq!(validate(&cross_node, FencingEnforcement::ExternallyEnforced), Vec::new());
    assert_eq!(validate(&same_node, FencingEnforcement::NodeLocalDurable), Vec::new());
    assert!(validate(&same_node, FencingEnforcement::ProcessLocal).contains(
        &AssignmentIssue::FencingStrengthInsufficient {
            available: FencingEnforcement::ProcessLocal,
            required: FencingEnforcement::NodeLocalDurable,
        }
    ));
}

// r[verify molten.fabric_membership.recoverable_pending_and_quarantined_slots]
#[test]
fn quarantine_may_record_an_uncertain_old_owner() {
    let active = active_assignment();
    let mut quarantine = command(&active, AssignmentCommandKind::Quarantine, "uncertain-quarantine");
    quarantine.uncertain_old_owner = true;
    let quarantined = apply_assignment_command(&active, &quarantine).expect("uncertain quarantine").next;
    assert_eq!(quarantined.state, AssignmentState::Quarantined);
    assert!(quarantined.uncertain_old_owner);
    let mut drain = command(&active, AssignmentCommandKind::BeginDrain, "uncertain-drain");
    drain.uncertain_old_owner = true;
    assert!(apply_assignment_command(&active, &drain).is_err(), "other commands still cannot claim uncertainty");
}

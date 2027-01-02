//! The issue collectors of composite admission, one family per function.

const THREE_REPLICAS: usize = 3;
const FIVE_REPLICAS: usize = 5;

/// Issues the descriptor carries on its own, before it meets a group.
pub(super) fn descriptor_issues(
    descriptor: &crate::acceleration::blueprint::ProfileDescriptor,
) -> alloc::vec::Vec<super::CompatibilityIssue> {
    let mut issues: alloc::vec::Vec<super::CompatibilityIssue> = empty_fields(descriptor).collect();
    issues.extend(policy_issues(descriptor).into_iter().flatten());
    issues.extend(base_voter_issue(descriptor));
    issues.extend(capability_issues(&descriptor.capabilities));
    issues.extend(evidence_issues(descriptor));
    issues.extend(
        crate::acceleration::charter::validate_classifier_contract(&descriptor.conflict_contract)
            .into_iter()
            .map(super::CompatibilityIssue::ConflictContract),
    );
    issues
}

/// A descriptor composes only with the live base built for its static voter count: a five-replica
/// descriptor over the three-voter base, or the reverse, is a wrong base.
// r[impl molten.consensus.fast_path_acceleration.compatibility]
fn base_voter_issue(
    descriptor: &crate::acceleration::blueprint::ProfileDescriptor,
) -> Option<super::CompatibilityIssue> {
    let expected = crate::acceleration::blueprint::live_raft_implementation_profile(&descriptor.topology.replicas)?;
    (descriptor.base.implementation_profile != expected).then_some(super::CompatibilityIssue::WrongBase)
}

fn empty_fields(
    descriptor: &crate::acceleration::blueprint::ProfileDescriptor,
) -> impl Iterator<Item = super::CompatibilityIssue> + '_ {
    [
        ("acceleration id", descriptor.identity.acceleration_id.as_str()),
        ("base algorithm profile", descriptor.base.algorithm_profile.as_str()),
        ("base implementation profile", descriptor.base.implementation_profile.as_str()),
        ("base implementation ref", descriptor.base.implementation_ref.as_str()),
        ("compatibility cohort ref", descriptor.compatibility_cohort_ref.as_str()),
        ("placement ref", descriptor.topology.placement_ref.as_str()),
        ("environment ref", descriptor.environment.environment_ref.as_str()),
        ("routing profile ref", descriptor.routing_profile_ref.as_str()),
        ("rollback posture ref", descriptor.rollback_posture_ref.as_str()),
    ]
    .into_iter()
    .filter(|(_, value)| value.trim().is_empty())
    .map(|(field, _)| super::CompatibilityIssue::EmptyField(field))
}

fn policy_issues(
    descriptor: &crate::acceleration::blueprint::ProfileDescriptor,
) -> [Option<super::CompatibilityIssue>; 7] {
    let recovery = descriptor.quorum_recovery;
    let is_recovery_complete = recovery.same_view_superquorum
        && recovery.all_active_proposer_promises
        && recovery.independent_acceleration_view
        && recovery.recovery_marker_via_base_log
        && recovery.recovery_before_new_view;
    let resources = descriptor.resources;
    let is_unbounded = resources.max_inflight_fast_attempts == 0
        || resources.max_recovery_set == 0
        || resources.max_fanout_per_attempt == 0;
    let is_substituted = match &descriptor.fallback {
        crate::acceleration::blueprint::FallbackPolicy::OriginalPath {
            base_implementation_profile,
        } => *base_implementation_profile != descriptor.base.implementation_profile,
        crate::acceleration::blueprint::FallbackPolicy::Deny => false,
    };
    let is_missing_non_claim = crate::acceleration::blueprint::required_non_claims()
        .iter()
        .any(|required| !descriptor.non_claims.contains(*required));
    let is_overclaiming = descriptor.claim_profile != crate::acceleration::blueprint::EXPERIMENTAL_DEFAULT_OFF_CLAIM;
    let is_disabled = descriptor.enablement == crate::acceleration::blueprint::EnablementPosture::Disabled;
    let issues = [
        (descriptor.schema != crate::acceleration::blueprint::ACCELERATION_DESCRIPTOR_SCHEMA)
            .then_some(super::CompatibilityIssue::UnsupportedSchema),
        (descriptor.identity.version == 0).then_some(super::CompatibilityIssue::EmptyField("acceleration version")),
        (!is_recovery_complete).then_some(super::CompatibilityIssue::RecoveryPolicyIncomplete),
        is_unbounded.then_some(super::CompatibilityIssue::ResourceEnvelopeUnbounded),
        is_substituted.then_some(super::CompatibilityIssue::FallbackSubstitution),
        (is_overclaiming || is_missing_non_claim).then_some(super::CompatibilityIssue::ClaimOverreach),
        is_disabled.then_some(super::CompatibilityIssue::Disabled),
    ];
    debug_assert_eq!(issues[6].is_some(), is_disabled);
    debug_assert_eq!(issues[3].is_some(), is_unbounded);
    issues
}

// r[impl molten.consensus.fast_path_acceleration.nonclaims]
fn capability_issues(
    scope: &crate::acceleration::blueprint::CapabilityScope,
) -> impl Iterator<Item = super::CompatibilityIssue> {
    let is_unsupported_command = scope.command_classes.is_empty()
        || scope
            .command_classes
            .iter()
            .any(|class| !crate::acceleration::blueprint::supported_command_classes().contains(class));
    let is_unsupported_read = scope
        .read_modes
        .iter()
        .any(|mode| !crate::acceleration::blueprint::supported_read_modes().contains(mode));
    let is_dynamic = scope.membership != crate::acceleration::blueprint::MembershipMode::Static;
    let is_byzantine = scope.fault_model != crate::acceleration::blueprint::FaultModel::CrashFault;
    debug_assert!(!crate::acceleration::blueprint::supported_command_classes().is_empty());
    debug_assert!(!crate::acceleration::blueprint::supported_read_modes().is_empty());
    [
        (is_dynamic, super::Capability::DynamicMembership),
        (is_byzantine, super::Capability::ByzantineFaults),
        (scope.leadership_transfer, super::Capability::LeadershipTransfer),
        (scope.interactive_transactions, super::Capability::InteractiveTransactions),
        (scope.cross_group_atomicity, super::Capability::CrossGroupAtomicity),
        (is_unsupported_command, super::Capability::CommandClass),
        (is_unsupported_read, super::Capability::ReadMode),
    ]
    .into_iter()
    .filter(|(is_unsupported, _)| *is_unsupported)
    .map(|(_, capability)| super::CompatibilityIssue::UnsupportedCapability(capability))
}

fn evidence_issues(
    descriptor: &crate::acceleration::blueprint::ProfileDescriptor,
) -> impl Iterator<Item = super::CompatibilityIssue> {
    let evidence = &descriptor.evidence;
    let expected_model = match descriptor.topology.replicas.len() {
        THREE_REPLICAS => Some(crate::envelope::THREE_REPLICA_PROFILE),
        FIVE_REPLICAS => Some(crate::envelope::FIVE_REPLICA_PROFILE),
        _ => None,
    };
    let is_model_missing =
        expected_model != Some(evidence.model_profile.as_str()) || evidence.model_run_ref.trim().is_empty();
    [
        (is_model_missing, super::EvidenceKind::Model),
        (evidence.conflict_fixtures_ref.trim().is_empty(), super::EvidenceKind::ConflictFixtures),
        (evidence.base_ordering_ref.trim().is_empty(), super::EvidenceKind::BaseOrdering),
        (evidence.base_live_engine_ref.trim().is_empty(), super::EvidenceKind::BaseLiveEngine),
    ]
    .into_iter()
    .filter(|(is_missing, _)| *is_missing)
    .map(|(_, kind)| super::CompatibilityIssue::EvidenceIncomplete(kind))
}

/// An identity outside the catalog, or a generation ahead of it, is unknown; one behind it is
/// stale.
pub(super) fn catalog_issue(
    descriptor: &crate::acceleration::blueprint::ProfileDescriptor,
    catalog: &[super::CatalogEntry],
) -> Option<super::CompatibilityIssue> {
    let Some(known) = catalog.iter().find(|known| known.identity == descriptor.identity) else {
        return Some(super::CompatibilityIssue::Unknown);
    };
    match descriptor.generation.cmp(&known.current_generation) {
        core::cmp::Ordering::Less => Some(super::CompatibilityIssue::Stale),
        core::cmp::Ordering::Equal => None,
        core::cmp::Ordering::Greater => Some(super::CompatibilityIssue::Unknown),
    }
}

// r[impl molten.consensus.fast_path_acceleration.base_prerequisites]
pub(super) fn group_issues(
    descriptor: &crate::acceleration::blueprint::ProfileDescriptor,
    group: &super::GroupObservation,
) -> alloc::vec::Vec<super::CompatibilityIssue> {
    let contract = &descriptor.conflict_contract;
    let is_wrong_domain = contract.application_schema_ref != group.application_schema_ref
        || contract.command_schema_ref != group.command_schema_ref;
    let is_unsupported_count = !matches!(group.membership.len(), THREE_REPLICAS | FIVE_REPLICAS);
    let is_other_ordering_evidence = descriptor.evidence.base_ordering_ref != group.base.ordering_evidence_ref;
    let scalar = [
        (descriptor.base != group.base.identity).then_some(super::CompatibilityIssue::WrongBase),
        (!group.base.live_engine).then_some(super::CompatibilityIssue::LiveIncompatible),
        is_other_ordering_evidence
            .then_some(super::CompatibilityIssue::EvidenceIncomplete(super::EvidenceKind::BaseOrdering)),
        (descriptor.topology.replicas != group.membership).then_some(super::CompatibilityIssue::WrongMembership),
        is_unsupported_count
            .then_some(super::CompatibilityIssue::UnsupportedCapability(super::Capability::ReplicaCount)),
        is_wrong_domain.then_some(super::CompatibilityIssue::WrongCommandDomain),
        (descriptor.environment.environment_ref != group.environment_ref)
            .then_some(super::CompatibilityIssue::WrongEnvironment),
    ];
    let ordering = crate::envelope::ordering_issues(&group.base.ordering)
        .into_iter()
        .flatten()
        .map(super::CompatibilityIssue::BaseOrdering);
    let issues: alloc::vec::Vec<_> = scalar.into_iter().flatten().chain(ordering).collect();
    debug_assert_eq!(scalar[1].is_some(), !group.base.live_engine);
    debug_assert_eq!(scalar[5].is_some(), is_wrong_domain);
    issues
}

/// Model and simulation selections may admit an experimental composite. A live selection denies:
/// the live shell is unimplemented and the base engine has no production decision receipt. A
/// production selection is the acceleration's own production verdict, which composite admission
/// feeds no descriptor ref, evidence, benchmark verdict, or operator approval, so it denies. Only
/// under `test-fixtures`, the experimental loopback harness selection (operator decision D1)
/// admits on the loopback experimental environment and nowhere else.
// r[impl molten.consensus.fast_path_acceleration.production_admission]
pub(super) fn selection_issues<P: crate::acceleration::warrant::BaseProductionAdmissionPort>(
    descriptor: &crate::acceleration::blueprint::ProfileDescriptor,
    production: &P,
) -> alloc::vec::Vec<super::CompatibilityIssue> {
    let mode_issues = match descriptor.environment.selection {
        crate::envelope::SelectionMode::PureModel | crate::envelope::SelectionMode::DeterministicSimulation => {
            return alloc::vec::Vec::new();
        }
        #[cfg(feature = "test-fixtures")]
        crate::envelope::SelectionMode::ExperimentalLoopbackHarness => harness_issues(descriptor),
        crate::envelope::SelectionMode::Live => live_issues(descriptor, production),
        crate::envelope::SelectionMode::Production => production_issues(descriptor, production),
    };
    let is_simulation_missing =
        descriptor.evidence.simulation_ref.as_deref().is_none_or(|value| value.trim().is_empty());
    let simulation_issue =
        is_simulation_missing.then_some(super::CompatibilityIssue::EvidenceIncomplete(super::EvidenceKind::Simulation));
    mode_issues.into_iter().chain(simulation_issue).collect()
}

fn base_admission<P: crate::acceleration::warrant::BaseProductionAdmissionPort>(
    descriptor: &crate::acceleration::blueprint::ProfileDescriptor,
    production: &P,
) -> crate::acceleration::warrant::BaseProductionAdmission {
    production.decide(&crate::acceleration::warrant::BaseProductionAdmissionRequest {
        base: &descriptor.base,
        environment_ref: &descriptor.environment.environment_ref,
    })
}

/// Base-receipt reasons keep their composite names, shared with live selections.
fn compatibility_issue(issue: crate::acceleration::verdict::ProductionIssue) -> super::CompatibilityIssue {
    match issue {
        crate::acceleration::verdict::ProductionIssue::BaseNotProductionAdmitted => {
            super::CompatibilityIssue::BaseNotProductionAdmitted
        }
        crate::acceleration::verdict::ProductionIssue::BaseReceiptMismatch => {
            super::CompatibilityIssue::BaseProductionReceiptMismatch
        }
        other => super::CompatibilityIssue::AccelerationProduction(other),
    }
}

fn live_issues<P: crate::acceleration::warrant::BaseProductionAdmissionPort>(
    descriptor: &crate::acceleration::blueprint::ProfileDescriptor,
    production: &P,
) -> alloc::vec::Vec<super::CompatibilityIssue> {
    let base = crate::acceleration::verdict::base_receipt_issue(descriptor, &base_admission(descriptor, production));
    core::iter::once(super::CompatibilityIssue::LiveSelectionDenied)
        .chain(base.map(compatibility_issue))
        .collect()
}

fn production_issues<P: crate::acceleration::warrant::BaseProductionAdmissionPort>(
    descriptor: &crate::acceleration::blueprint::ProfileDescriptor,
    production: &P,
) -> alloc::vec::Vec<super::CompatibilityIssue> {
    let base = base_admission(descriptor, production);
    let input = crate::acceleration::verdict::ProductionInput {
        request: crate::acceleration::verdict::ProductionRequest {
            descriptor,
            descriptor_ref: "",
            evaluated_at: None,
        },
        base_receipt: &base,
        evidence: None,
        benchmark_verdict: None,
        approval: None,
        rollback_ref: &descriptor.rollback_posture_ref,
    };
    debug_assert!(input.evidence.is_none());
    debug_assert!(input.approval.is_none());
    match crate::acceleration::verdict::decide_production(&input) {
        crate::acceleration::verdict::ProductionDecision::Admitted(_) => alloc::vec::Vec::new(),
        crate::acceleration::verdict::ProductionDecision::Denied(issues) => {
            issues.into_iter().map(compatibility_issue).collect()
        }
    }
}

#[cfg(feature = "test-fixtures")]
fn harness_issues(
    descriptor: &crate::acceleration::blueprint::ProfileDescriptor,
) -> alloc::vec::Vec<super::CompatibilityIssue> {
    let is_loopback =
        descriptor.environment.environment_ref == crate::acceleration::verdict::LOOPBACK_EXPERIMENTAL_ENVIRONMENT;
    (!is_loopback)
        .then_some(super::CompatibilityIssue::ExperimentalHarnessOffLoopback)
        .into_iter()
        .collect()
}

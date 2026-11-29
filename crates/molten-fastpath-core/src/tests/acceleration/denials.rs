//! Descriptor-local denials: unsupported capabilities, fallback substitution, claim overreach,
//! malformed policy, and the live and production selections that must deny whatever the base
//! production-admission port reports.

type Decision = crate::acceleration::compose::AccelerationDecision;
type Issue = crate::acceleration::compose::CompatibilityIssue;
type Capability = crate::acceleration::compose::Capability;
type Blueprint = crate::acceleration::blueprint::AccelerationDescriptor;
type CapabilityMutation = fn(&mut crate::acceleration::blueprint::CapabilityScope);

const THREE: usize = crate::tests::support::THREE_NODES;

/// A test-only port standing in for a future decision receipt; no production artifact uses it.
struct ReceiptedForTest(crate::acceleration::warrant::BaseProductionReceipt);

impl crate::acceleration::warrant::BaseProductionAdmissionPort for ReceiptedForTest {
    fn decide(
        &self,
        _request: &crate::acceleration::warrant::BaseProductionAdmissionRequest<'_>,
    ) -> crate::acceleration::warrant::BaseProductionAdmission {
        crate::acceleration::warrant::BaseProductionAdmission::Receipted(self.0.clone())
    }
}

fn matching_receipt() -> crate::acceleration::warrant::BaseProductionReceipt {
    crate::acceleration::warrant::BaseProductionReceipt {
        decision_ref: "blake3:test-only-decision".to_owned(),
        base: super::fixtures::base_identity(),
        environment_ref: super::fixtures::ENVIRONMENT.to_owned(),
    }
}

fn admit_with<P: crate::acceleration::warrant::BaseProductionAdmissionPort>(
    descriptor: &Blueprint,
    production: &P,
) -> Decision {
    super::fixtures::admit_selected(
        crate::acceleration::compose::GroupSelection::Explicit(descriptor),
        &super::fixtures::group(THREE),
        production,
    )
}

fn unreceipted(descriptor: &Blueprint) -> Decision {
    admit_with(descriptor, &crate::acceleration::warrant::UnreceiptedBaseProduction)
}

fn selected(selection: crate::envelope::SelectionMode) -> Blueprint {
    let mut descriptor = super::fixtures::descriptor(THREE);
    descriptor.environment.selection = selection;
    descriptor.evidence.simulation_ref = Some("blake3:acceleration-simulation".to_owned());
    descriptor
}

/// A composite production denial: the acceleration's own verdict, fed no descriptor ref,
/// evidence, benchmark verdict, or approval on the loopback environment, plus any base issue.
fn unadmitted_production(base: Option<Issue>) -> Decision {
    let verdict = [
        crate::acceleration::verdict::ProductionIssue::UndeclaredEnvironment,
        crate::acceleration::verdict::ProductionIssue::EmptyDescriptorRef,
        crate::acceleration::verdict::ProductionIssue::EvidenceMissing,
        crate::acceleration::verdict::ProductionIssue::BenchmarkVerdictMissing,
        crate::acceleration::verdict::ProductionIssue::ApprovalMissing,
    ];
    Decision::Denied(verdict.into_iter().map(Issue::AccelerationProduction).chain(base).collect())
}

// r[verify molten.consensus.fast_path_acceleration.nonclaims]
#[test]
fn every_unsupported_capability_denies() {
    let cases: [(CapabilityMutation, Capability); 7] = [
        (
            |scope| scope.membership = crate::acceleration::blueprint::MembershipMode::Dynamic,
            Capability::DynamicMembership,
        ),
        (
            |scope| scope.fault_model = crate::acceleration::blueprint::FaultModel::Byzantine,
            Capability::ByzantineFaults,
        ),
        (|scope| scope.leadership_transfer = true, Capability::LeadershipTransfer),
        (|scope| scope.interactive_transactions = true, Capability::InteractiveTransactions),
        (|scope| scope.cross_group_atomicity = true, Capability::CrossGroupAtomicity),
        (
            |scope| _ = scope.command_classes.insert(crate::acceleration::blueprint::CommandClass::Range),
            Capability::CommandClass,
        ),
        (
            |scope| _ = scope.read_modes.insert(crate::acceleration::blueprint::ReadMode::LeaseLocal),
            Capability::ReadMode,
        ),
    ];
    for (mutate, capability) in cases {
        let mut descriptor = super::fixtures::descriptor(THREE);
        mutate(&mut descriptor.capabilities);
        assert_eq!(unreceipted(&descriptor), Decision::Denied(vec![Issue::UnsupportedCapability(capability)]));
    }
}

// r[verify molten.consensus.fast_path_acceleration.compatibility]
#[test]
fn a_fallback_naming_another_engine_is_a_substitution() {
    let mut descriptor = super::fixtures::descriptor(THREE);
    descriptor.fallback = crate::acceleration::blueprint::FallbackPolicy::OriginalPath {
        base_implementation_profile: "in-process-raft-control-registry-v1".to_owned(),
    };
    descriptor.enablement = crate::acceleration::blueprint::EnablementPosture::Disabled;
    assert_eq!(unreceipted(&descriptor), Decision::Denied(vec![Issue::Disabled, Issue::FallbackSubstitution]));
}

// r[verify molten.consensus.fast_path_acceleration.nonclaims]
#[test]
fn production_claims_and_dropped_non_claims_overreach() {
    let mut production_claim = super::fixtures::descriptor(THREE);
    production_claim.claim_profile = "production-admitted".to_owned();
    assert_eq!(super::fixtures::issues_of(&production_claim), vec![Issue::ClaimOverreach]);

    let mut dropped = super::fixtures::descriptor(THREE);
    dropped.non_claims.remove("no-production-admission");
    assert_eq!(super::fixtures::issues_of(&dropped), vec![Issue::ClaimOverreach]);
}

// r[verify molten.consensus.fast_path_acceleration.profile]
#[test]
fn malformed_schema_policy_resources_and_contract_deny() {
    let mut malformed = super::fixtures::descriptor(THREE);
    malformed.schema = "molten.consensus.fastpath-acceleration-descriptor.v0".to_owned();
    malformed.routing_profile_ref = String::new();
    malformed.quorum_recovery.recovery_before_new_view = false;
    malformed.resources.max_recovery_set = 0;
    malformed.conflict_contract.version = 2;
    assert_eq!(super::fixtures::issues_of(&malformed), vec![
        Issue::ConflictContract(crate::acceleration::charter::ClassifierContractIssue::UnsupportedVersion),
        Issue::EmptyField("routing profile ref"),
        Issue::RecoveryPolicyIncomplete,
        Issue::ResourceEnvelopeUnbounded,
        Issue::UnsupportedSchema,
    ]);
}

// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[test]
fn live_and_production_selections_deny_without_a_base_decision_receipt() {
    let live = unreceipted(&selected(crate::envelope::SelectionMode::Live));
    assert_eq!(live, Decision::Denied(vec![Issue::BaseNotProductionAdmitted, Issue::LiveSelectionDenied]));
    let production = unreceipted(&selected(crate::envelope::SelectionMode::Production));
    assert_eq!(production, unadmitted_production(Some(Issue::BaseNotProductionAdmitted)));
    let mut unsimulated = selected(crate::envelope::SelectionMode::Live);
    unsimulated.evidence.simulation_ref = None;
    let missing_simulation = Issue::EvidenceIncomplete(crate::acceleration::compose::EvidenceKind::Simulation);
    assert!(unreceipted(&unsimulated).issues().contains(&missing_simulation));
}

/// Even a matching base receipt does not admit production acceleration: composite admission feeds
/// the acceleration's own verdict no evidence, benchmark verdict, or approval. A receipt for
/// another base or environment is a mismatch.
// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[test]
fn a_base_receipt_is_necessary_but_not_sufficient_for_production() {
    let production = selected(crate::envelope::SelectionMode::Production);
    assert_eq!(admit_with(&production, &ReceiptedForTest(matching_receipt())), unadmitted_production(None));
    let mut elsewhere = matching_receipt();
    elsewhere.environment_ref = "other-environment".to_owned();
    assert_eq!(
        admit_with(&production, &ReceiptedForTest(elsewhere)),
        unadmitted_production(Some(Issue::BaseProductionReceiptMismatch))
    );
}

// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[test]
fn the_unreceipted_port_denies_every_request() {
    let base = super::fixtures::base_identity();
    let request = crate::acceleration::warrant::BaseProductionAdmissionRequest {
        base: &base,
        environment_ref: super::fixtures::ENVIRONMENT,
    };
    let decision = crate::acceleration::warrant::BaseProductionAdmissionPort::decide(
        &crate::acceleration::warrant::UnreceiptedBaseProduction,
        &request,
    );
    assert_eq!(
        decision,
        crate::acceleration::warrant::BaseProductionAdmission::Denied(
            crate::acceleration::warrant::BaseProductionDenial::DecisionReceiptUnavailable
        )
    );
}

// r[verify molten.consensus.no_std_raft_and_reliability_kernels]
#[test]
fn acceleration_rejections_name_their_family() {
    assert_eq!(
        crate::Rejection::from(Issue::UnsupportedCapability(Capability::DynamicMembership)).to_string(),
        "acceleration-compatibility:unsupported-capability:DynamicMembership"
    );
    assert_eq!(
        crate::Rejection::from(crate::acceleration::tether::DualPathIssue::FieldMismatch("fencing epoch")).to_string(),
        "dual-path:field-mismatch:fencing epoch"
    );
    assert_eq!(
        crate::Rejection::from(crate::acceleration::charter::ClassifierContractIssue::UnsupportedVersion).to_string(),
        "conflict-classifier:unsupported-version"
    );
}

/// Whatever the enablement, fallback policy, or port answer, a live or production selection never
/// admits and never emits fast-path traffic.
// r[verify molten.consensus.fast_path_acceleration.production_admission]
#[hegel::test(test_cases = 64)]
fn hegel_live_and_production_selections_never_admit(tc: hegel::TestCase) {
    let is_production = tc.draw(hegel::generators::booleans());
    let is_receipted = tc.draw(hegel::generators::booleans());
    let is_enabled = tc.draw(hegel::generators::booleans());
    let is_fallback = tc.draw(hegel::generators::booleans());
    let mode = if is_production {
        crate::envelope::SelectionMode::Production
    } else {
        crate::envelope::SelectionMode::Live
    };
    let mut descriptor = selected(mode);
    if !is_enabled {
        descriptor.enablement = crate::acceleration::blueprint::EnablementPosture::Disabled;
    }
    if !is_fallback {
        descriptor.fallback = crate::acceleration::blueprint::FallbackPolicy::Deny;
    }
    let decision = if is_receipted {
        admit_with(&descriptor, &ReceiptedForTest(matching_receipt()))
    } else {
        unreceipted(&descriptor)
    };
    assert!(matches!(decision, Decision::Denied(_)), "{decision:?}");
    assert!(!decision.emits_fast_path_traffic());
}

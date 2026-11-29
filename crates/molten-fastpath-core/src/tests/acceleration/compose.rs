//! Composite admission: exact composition, base-only and fallback outcomes, and the denials of a
//! descriptor that does not match the running group's exact base engine.

type Decision = crate::acceleration::compose::AccelerationDecision;
type Issue = crate::acceleration::compose::CompatibilityIssue;
type Evidence = crate::acceleration::compose::EvidenceKind;

const THREE: usize = crate::tests::support::THREE_NODES;
const FIVE: usize = crate::tests::support::FIVE_NODES;

fn assert_denied(decision: &Decision, issue: Issue) {
    assert!(matches!(decision, Decision::Denied(_)), "expected denial, got {decision:?}");
    assert!(decision.issues().contains(&issue), "missing {issue} in {decision:?}");
    assert!(!decision.emits_fast_path_traffic());
}

fn assert_fallback(decision: &Decision, issue: Issue) {
    assert!(matches!(decision, Decision::FallbackToBase(_)), "expected fallback, got {decision:?}");
    assert!(decision.issues().contains(&issue), "missing {issue} in {decision:?}");
    assert!(!decision.emits_fast_path_traffic());
}

// r[verify molten.consensus.fast_path_acceleration.profile]
// r[verify molten.consensus.fast_path_acceleration.compatibility]
#[test]
fn exact_three_and_five_replica_composites_admit_with_the_base_as_original_path() {
    let selections = [
        crate::envelope::SelectionMode::PureModel,
        crate::envelope::SelectionMode::DeterministicSimulation,
    ];
    for node_count in [THREE, FIVE] {
        for selection in selections {
            let mut descriptor = super::fixtures::descriptor(node_count);
            descriptor.environment.selection = selection;
            let decision = super::fixtures::admit(&descriptor, &super::fixtures::group(node_count));
            let Decision::Admitted(composite) = &decision else {
                panic!("{node_count} replicas under {selection:?} did not admit: {decision:?}");
            };
            assert_eq!(composite.base, super::fixtures::base_identity_for(node_count));
            assert_eq!(composite.acceleration, super::fixtures::identity());
            assert_eq!(composite.quorums, crate::tests::support::quorums(node_count));
            assert!(decision.emits_fast_path_traffic());
        }
    }
}

// r[verify molten.consensus.fast_path_acceleration.profile]
#[test]
fn absent_selection_leaves_the_base_engine_unwrapped() {
    let decision = super::fixtures::admit_selected(
        crate::acceleration::compose::GroupSelection::Absent,
        &super::fixtures::group(THREE),
        &crate::acceleration::warrant::UnreceiptedBaseProduction,
    );
    assert_eq!(decision, Decision::BaseOnly);
    assert!(!decision.emits_fast_path_traffic());
}

// r[verify molten.consensus.fast_path_acceleration.compatibility]
// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn a_disabled_descriptor_falls_back_only_when_policy_permits() {
    let mut disabled = super::fixtures::descriptor(THREE);
    disabled.enablement = crate::acceleration::blueprint::EnablementPosture::Disabled;
    let group = super::fixtures::group(THREE);
    assert_eq!(super::fixtures::admit(&disabled, &group), Decision::FallbackToBase(vec![Issue::Disabled]));
    disabled.fallback = crate::acceleration::blueprint::FallbackPolicy::Deny;
    assert_denied(&super::fixtures::admit(&disabled, &group), Issue::Disabled);
}

// r[verify molten.consensus.fast_path_acceleration.profile]
#[test]
fn a_silently_defaulted_selection_denies_even_with_a_fallback_policy() {
    let descriptor = super::fixtures::descriptor(THREE);
    let decision = super::fixtures::admit_selected(
        crate::acceleration::compose::GroupSelection::Defaulted(&descriptor),
        &super::fixtures::group(THREE),
        &crate::acceleration::warrant::UnreceiptedBaseProduction,
    );
    assert_eq!(decision, Decision::Denied(vec![Issue::SilentlyDefaulted]));
}

// r[verify molten.consensus.fast_path_acceleration.compatibility]
#[test]
fn unknown_and_stale_generations_never_activate() {
    let group = super::fixtures::group(THREE);
    let mut stale = super::fixtures::descriptor(THREE);
    stale.generation = super::fixtures::GENERATION - 1;
    assert_fallback(&super::fixtures::admit(&stale, &group), Issue::Stale);

    let mut ahead = super::fixtures::descriptor(THREE);
    ahead.generation = super::fixtures::GENERATION + 1;
    assert_denied(&super::fixtures::admit(&ahead, &group), Issue::Unknown);

    let mut unregistered = super::fixtures::descriptor(THREE);
    unregistered.identity.version = 2;
    assert_denied(&super::fixtures::admit(&unregistered, &group), Issue::Unknown);
}

// r[verify molten.consensus.fast_path_acceleration.compatibility]
// r[verify molten.consensus.fast_path_acceleration.nonclaims]
#[test]
fn missing_model_and_live_engine_evidence_is_incomplete() {
    let mut wrong_model = super::fixtures::descriptor(FIVE);
    wrong_model.evidence.model_profile = crate::envelope::THREE_REPLICA_PROFILE.to_owned();
    let five = super::fixtures::group(FIVE);
    assert_fallback(&super::fixtures::admit(&wrong_model, &five), Issue::EvidenceIncomplete(Evidence::Model));

    let mut missing_run = super::fixtures::descriptor(THREE);
    missing_run.evidence.model_run_ref = " ".to_owned();
    assert_eq!(super::fixtures::issues_of(&missing_run), vec![Issue::EvidenceIncomplete(Evidence::Model)]);

    let mut missing_live = super::fixtures::descriptor(THREE);
    missing_live.evidence.base_live_engine_ref = String::new();
    assert_eq!(super::fixtures::issues_of(&missing_live), vec![Issue::EvidenceIncomplete(Evidence::BaseLiveEngine)]);

    let mut missing_fixtures = super::fixtures::descriptor(THREE);
    missing_fixtures.evidence.conflict_fixtures_ref = String::new();
    assert_eq!(super::fixtures::issues_of(&missing_fixtures), vec![Issue::EvidenceIncomplete(
        Evidence::ConflictFixtures
    )]);
}

// r[verify molten.consensus.fast_path_acceleration.compatibility]
#[test]
fn a_different_base_implementation_or_version_denies_before_activation() {
    let group = super::fixtures::group(THREE);
    let mut other_version = super::fixtures::descriptor(THREE);
    other_version.base.implementation_ref = "blake3:live-raft-static-v1-older-build".to_owned();
    assert_denied(&super::fixtures::admit(&other_version, &group), Issue::WrongBase);

    let mut model_base = super::fixtures::group(THREE);
    model_base.base.identity.implementation_profile = "in-process-raft-control-registry-v1".to_owned();
    model_base.base.live_engine = false;
    let decision = super::fixtures::admit(&super::fixtures::descriptor(THREE), &model_base);
    assert_eq!(decision, Decision::Denied(vec![Issue::LiveIncompatible, Issue::WrongBase]));
}

// r[verify molten.consensus.fast_path_acceleration.compatibility]
#[test]
fn a_base_without_a_live_engine_is_live_incompatible() {
    let mut group = super::fixtures::group(THREE);
    group.base.live_engine = false;
    let decision = super::fixtures::admit(&super::fixtures::descriptor(THREE), &group);
    assert_eq!(decision, Decision::Denied(vec![Issue::LiveIncompatible]));
}

// r[verify molten.consensus.fast_path_acceleration.compatibility]
#[test]
fn membership_command_domain_and_environment_must_match_the_running_group() {
    let descriptor = super::fixtures::descriptor(THREE);
    let mut other_members = super::fixtures::group(THREE);
    other_members.membership.remove(&crate::tests::support::replica(2));
    other_members.membership.insert("node-9".to_owned());
    assert_denied(&super::fixtures::admit(&descriptor, &other_members), Issue::WrongMembership);
    assert_denied(&super::fixtures::admit(&descriptor, &super::fixtures::group(FIVE)), Issue::WrongMembership);

    let mut other_schema = super::fixtures::group(THREE);
    other_schema.command_schema_ref = "molten-kv-command-v2".to_owned();
    assert_denied(&super::fixtures::admit(&descriptor, &other_schema), Issue::WrongCommandDomain);

    let mut other_environment = super::fixtures::group(THREE);
    other_environment.environment_ref = "geo-wan-v1".to_owned();
    assert_denied(&super::fixtures::admit(&descriptor, &other_environment), Issue::WrongEnvironment);
}

// r[verify molten.consensus.fast_path_acceleration.base_prerequisites]
#[test]
fn base_receive_proposal_and_execution_reordering_deny_the_transparent_profile() {
    let descriptor = super::fixtures::descriptor(THREE);
    let mut receive = super::fixtures::group(THREE);
    receive.base.ordering.receive_order_preserved = false;
    let receive_issue = Issue::BaseOrdering(crate::envelope::ProfileIssue::BaseReceiveReordersWithoutEvidence);
    assert_denied(&super::fixtures::admit(&descriptor, &receive), receive_issue);
    receive.base.ordering.acknowledgement_waits_for_proposal_evidence = true;
    assert!(matches!(super::fixtures::admit(&descriptor, &receive), Decision::Admitted(_)));

    let mut proposal = super::fixtures::group(THREE);
    proposal.base.ordering.proposal_order_preserved = false;
    let proposal_issue = Issue::BaseOrdering(crate::envelope::ProfileIssue::BaseProposalReorders);
    assert_denied(&super::fixtures::admit(&descriptor, &proposal), proposal_issue);

    let mut execution = super::fixtures::group(THREE);
    execution.base.ordering.execution_order_preserved = false;
    let execution_issue = Issue::BaseOrdering(crate::envelope::ProfileIssue::BaseExecutionReorders);
    assert_denied(&super::fixtures::admit(&descriptor, &execution), execution_issue);

    let mut other_evidence = super::fixtures::group(THREE);
    other_evidence.base.ordering_evidence_ref = "blake3:other-ordering-evidence".to_owned();
    let evidence_issue = Issue::EvidenceIncomplete(Evidence::BaseOrdering);
    assert_fallback(&super::fixtures::admit(&descriptor, &other_evidence), evidence_issue);
}

// r[verify molten.consensus.fast_path_acceleration.compatibility]
#[test]
fn losing_one_replica_disables_only_the_three_replica_fast_path() {
    for (node_count, expected_fast) in [(THREE, false), (FIVE, true)] {
        let decision =
            super::fixtures::admit(&super::fixtures::descriptor(node_count), &super::fixtures::group(node_count));
        let Decision::Admitted(composite) = decision else {
            panic!("{node_count} replicas did not admit");
        };
        let mut reachable = composite.membership.clone();
        let all = crate::acceleration::compose::path_availability(&composite, &reachable);
        assert!(all.base_available);
        assert!(all.fast_available);
        reachable.remove(&crate::tests::support::replica(0));
        let degraded = crate::acceleration::compose::path_availability(&composite, &reachable);
        assert!(degraded.base_available);
        assert_eq!(degraded.fast_available, expected_fast, "{node_count} replicas");
    }
}

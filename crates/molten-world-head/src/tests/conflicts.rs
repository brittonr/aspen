use super::*;

#[test]
fn signer_role_and_authority_come_from_trusted_policy_and_authority_port() {
    // r[verify molten.world_commit.world_head_truthful_receipts_and_verified_signers]
    let temporary = cap_tempfile::tempdir(cap_std::ambient_authority()).expect("temporary state root");
    let root =
        molten_node_host::node_state::DirectoryRoot::from_dir(temporary.try_clone().expect("clone temporary root"));
    root.create_layout().expect("node state layout");
    let storage = root.namespace(molten_node_host::node_state::NamespaceKind::Storage).expect("storage namespace");
    let secrets = root.secrets().expect("secrets namespace");
    let mut signer = signing_adapter(&secrets);
    let mut store = LocalTipLedger::open(&storage).expect("world-head store");

    // Branch authority is admitted, but the authority port does not admit the signer.
    let create = signed_request(&mut signer, create_claim());
    let mut signer_denied = TestAuthority::new(true);
    signer_denied.signer_admitted = false;
    let denied = apply_tip_transition(&mut store, &mut signer_denied, &create).expect("signer denial");
    assert_eq!(denied.status, TipExecutionStatus::Denied);
    assert!(denied.issues.contains(&molten_core::world_head::TipError::SignerAuthorityDenied));
    assert_eq!(receipt_decision(&denied.receipt), "denied");

    // A recovery key's signature carries its trusted recovery role, which this policy excludes.
    let (_, recovery, _) = sign_tip_claim(&mut signer, &create.claim, molten_core::world_head::TipSignerRole::Recovery)
        .expect("recovery signature");
    let mut recovery_request = create.clone();
    recovery_request.authentication_policy = authentication_policy(&recovery);
    recovery_request.signatures = vec![recovery.clone()];
    let mut authority = TestAuthority::new(true);
    let wrong_role = apply_tip_transition(&mut store, &mut authority, &recovery_request).expect("wrong role result");
    assert_eq!(wrong_role.status, TipExecutionStatus::Denied);
    assert!(wrong_role.issues.contains(&molten_core::world_head::TipError::UnknownSignerRole));
    assert_eq!(authority.signer_roles, vec![molten_core::world_head::TipSignerRole::Recovery]);

    // Relabeling the carrier's key id as the maintainer key breaks the signed statement, even when
    // the policy trusts the same key identity under the maintainer key id.
    let mut relabeled = recovery.clone();
    relabeled.key_id = tip_signer_key_id(molten_core::world_head::TipSignerRole::Maintainer);
    let mut forged_request = recovery_request;
    forged_request
        .authentication_policy
        .trusted_keys
        .push(authentication_policy(&relabeled).trusted_keys.remove(0));
    forged_request.signatures = vec![relabeled];
    let forged =
        apply_tip_transition(&mut store, &mut TestAuthority::new(true), &forged_request).expect("forged role result");
    assert_eq!(forged.status, TipExecutionStatus::Denied);
    assert!(forged.issues.contains(&molten_core::world_head::TipError::AuthenticationDenied));
    assert!(store.read_head(&branch()).unwrap().is_none());

    assert_eq!(tip_signer_role(&recovery.key_id), Some(molten_core::world_head::TipSignerRole::Recovery));
    assert_eq!(tip_signer_role("operator-key"), None);
}

#[test]
fn competing_plans_are_stored_as_a_stable_conflict_set() {
    // r[verify molten.world_heads.conflicts]
    let left = admitted_plan(PlanFixture {
        successor: "left",
        claim_label: "left-claim",
    });
    let right = admitted_plan(PlanFixture {
        successor: "right",
        claim_label: "right-claim",
    });
    let temporary = cap_tempfile::tempdir(cap_std::ambient_authority()).expect("temporary state root");
    let root =
        molten_node_host::node_state::DirectoryRoot::from_dir(temporary.try_clone().expect("clone temporary root"));
    root.create_layout().expect("node state layout");
    let storage = root.namespace(molten_node_host::node_state::NamespaceKind::Storage).expect("storage namespace");
    let mut store = LocalTipLedger::open(&storage).expect("world-head store");

    let (conflict, canonical) = record_tip_conflict(
        &mut store,
        &[right.clone(), left.clone()],
        molten_core::world_head::MAX_WORLD_HEAD_CONFLICTS,
    )
    .expect("record conflict")
    .expect("conflict");
    assert_eq!(conflict.members.len(), 2);
    assert_eq!(store.read_conflicts(&branch()).unwrap(), vec![canonical.bytes]);

    let repeated = record_tip_conflict(&mut store, &[left, right], molten_core::world_head::MAX_WORLD_HEAD_CONFLICTS)
        .expect("repeat conflict")
        .expect("conflict");
    assert_eq!(repeated.0.conflict_ref, conflict.conflict_ref);
}

#[test]
fn conflict_reads_accept_the_record_limit_and_deny_one_past() {
    let temporary = cap_tempfile::tempdir(cap_std::ambient_authority()).expect("temporary state root");
    let root =
        molten_node_host::node_state::DirectoryRoot::from_dir(temporary.try_clone().expect("clone temporary root"));
    root.create_layout().expect("node state layout");
    let storage = root.namespace(molten_node_host::node_state::NamespaceKind::Storage).expect("storage namespace");
    let mut store = LocalTipLedger::open(&storage).expect("world-head store");
    let plans = [
        admitted_plan(PlanFixture {
            successor: "left",
            claim_label: "left-claim",
        }),
        admitted_plan(PlanFixture {
            successor: "right",
            claim_label: "right-claim",
        }),
    ];
    let (conflict, canonical) =
        record_tip_conflict(&mut store, &plans, molten_core::world_head::MAX_WORLD_HEAD_CONFLICTS)
            .expect("record conflict")
            .expect("conflict");
    let record_fabricated = |store: &mut LocalTipLedger, index: usize| {
        let mut fabricated = canonical.clone();
        fabricated.conflict_ref = reference(&format!("fabricated-conflict-{index}"));
        fabricated.bytes = fabricated.conflict_ref.clone().into_bytes();
        store.record_conflict(&conflict, &fabricated).expect("record fabricated conflict");
    };
    for index in 1..MAX_WORLD_HEAD_CONFLICT_RECORDS {
        record_fabricated(&mut store, index);
    }
    let at_limit = store.read_conflicts(&branch()).expect("conflicts at the record limit");
    assert_eq!(at_limit.len(), MAX_WORLD_HEAD_CONFLICT_RECORDS);

    record_fabricated(&mut store, MAX_WORLD_HEAD_CONFLICT_RECORDS);
    assert_eq!(
        store.read_conflicts(&branch()),
        Err(TipPortError::new("conflict-record-limit", "branch conflict records exceed the read bound")),
        "one-past reads deny without returning a partial conflict list"
    );
}

struct PlanFixture<'a> {
    successor: &'a str,
    claim_label: &'a str,
}

fn admitted_plan(fixture: PlanFixture<'_>) -> molten_core::world_head::TipTransitionPlan {
    let claim = advance_claim(fixture.successor);
    let request = molten_core::world_head::TipPlanRequest {
        claim_ref: molten_core::world_head::WorldHeadClaimRef::new(reference(fixture.claim_label)).expect("claim ref"),
        claim,
        current: Some(molten_core::world_head::TipState {
            branch_id: branch(),
            branch_class: molten_core::world_head::TipBranchClass::Local,
            head: commit("root"),
            generation: INITIAL_GENERATION,
            policy_ref: policy_ref(),
        }),
        history: history(),
        policy: tip_policy(),
        authentication: molten_core::world_head::TipAuthenticationObservation {
            statement_ref: molten_core::world_head::WorldHeadStatementRef::new(reference("statement"))
                .expect("statement ref"),
            decision_ref: molten_core::world_head::WorldHeadAuthenticationDecisionRef::new(reference("decision"))
                .expect("decision ref"),
            passed: true,
            purpose_matches: true,
            policy_matches: true,
            signers: vec![molten_core::world_head::TipSignerObservation {
                key_identity_ref: reference("key"),
                role: Some(molten_core::world_head::TipSignerRole::Maintainer),
                authenticated: true,
                current: true,
                revoked: false,
                authority_admitted: true,
            }],
        },
        authority: molten_core::world_head::TipAuthorityObservation {
            authority_ref: molten_core::world_head::WorldHeadAuthorityRef::new(reference("authority"))
                .expect("authority ref"),
            policy_ref: policy_ref(),
            admitted: true,
            observed_generation: INITIAL_GENERATION,
        },
        currentness: molten_core::world_head::TipCurrentnessObservation {
            durable_generation_observed: true,
            independent_ref: None,
        },
        bounds: molten_core::world_head::TipBounds::standard(),
    };
    match molten_core::world_head::plan_tip_transition(&request) {
        molten_core::world_head::TipDecision::Admitted(plan) => {
            assert_eq!(plan.after.head, commit(fixture.successor));
            assert_eq!(plan.after.branch_id, branch());
            plan
        }
        decision => panic!("expected plan, got {decision:?}"),
    }
}

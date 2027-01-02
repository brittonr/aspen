use molten::world_head::WorldHeadStatePort;

use super::*;

pub fn seed(root: &DirectoryRoot, policy_ref: &WorldHeadPolicyRef) -> TestResult {
    let storage = root.namespace(NamespaceKind::Storage).map_err(|err| fail("storage", err))?;
    let mut heads = molten::world_head::LocalTipLedger::open(&storage).map_err(|err| fail("head store", err))?;
    let state = molten_core::world_head::TipState {
        branch_id: TipBranchId::new("release").map_err(|err| fail("branch", err))?,
        branch_class: molten_core::world_head::TipBranchClass::Candidate,
        head: molten_core::world_commit::WorldCommitRef::new(reference("active")).map_err(|err| fail("head", err))?,
        generation: 1,
        policy_ref: policy_ref.clone(),
    };
    let claim_ref =
        molten_core::world_head::WorldHeadClaimRef::new(reference("seed-claim")).map_err(|err| fail("claim", err))?;
    let plan = molten_core::world_head::TipTransitionPlan {
        claim_ref: claim_ref.clone(),
        before: None,
        after: state,
        choregraph_before_identity: None,
        choregraph_after_identity: reference("seed-choregraph"),
        currentness: molten_core::world_head::TipCurrentnessClass::RelativeToObservedStore,
    };
    let statement_ref = molten_core::world_head::WorldHeadStatementRef::new(reference("seed-statement"))
        .map_err(|err| fail("statement", err))?;
    let receipt =
        molten::world_head::canonical_tip_transition_receipt(&molten::world_head::TipTransitionReceiptInput {
            decision: "admitted",
            plan: Some(&plan),
            claim_ref: &claim_ref,
            statement_ref: &statement_ref,
            authentication_decision_ref: &reference("seed-authentication"),
            authority_ref: &reference("seed-authority"),
            issue_codes: &[],
        })
        .map_err(|err| fail("receipt", err))?;
    let seed_authority = molten_core::world_head::WorldHeadAuthorityRef::new(reference("seed-authority"))
        .map_err(|err| fail("authority", err))?;
    heads
        .apply_transition(&plan, &receipt, |_observed| {
            Ok(molten::world_head::TipFreshAdmission {
                authentication_passed: true,
                authority: molten_core::world_head::TipAuthorityObservation {
                    authority_ref: seed_authority.clone(),
                    policy_ref: policy_ref.clone(),
                    admitted: true,
                    observed_generation: 0,
                },
            })
        })
        .map_err(|err| fail("seed", err))?;
    debug_assert_eq!(plan.after.generation, 1);
    debug_assert_eq!(plan.after.branch_id.as_str(), "release");
    Ok(())
}

pub fn assert_unchanged(root: &DirectoryRoot) -> TestResult {
    let storage = root.namespace(NamespaceKind::Storage).map_err(|err| fail("storage", err))?;
    let store = LocalRolloutLedger::open(&storage).map_err(|err| fail("store", err))?;
    assert!(store.list_reservations().map_err(|err| fail("reservations", err))?.is_empty());
    let branch = TipBranchId::new("release").map_err(|err| fail("branch", err))?;
    let head = store
        .read_head(&branch)
        .map_err(|err| fail("head", err))?
        .ok_or_else(|| "missing head".to_string())?;
    assert_eq!(head.head.as_str(), reference("active"));
    let receipts_path = RelativePath::parse("world-promotion/receipts").map_err(|err| fail("path", err))?;
    let receipts_dir = storage.existing_subdir(&receipts_path).map_err(|err| fail("dir", err))?;
    if let Some(dir) = receipts_dir {
        assert!(dir.list_entries().map_err(|err| fail("entries", err))?.is_empty());
    }
    Ok(())
}

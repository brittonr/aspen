use molten::world_head::LocalWorldHeadStore;
use molten::world_head::WorldHeadFreshAdmission;
use molten::world_head::WorldHeadStatePort;
use molten::world_head::WorldHeadTransitionReceiptInput;
use molten::world_head::canonical_world_head_transition_receipt;
use molten_core::world_commit::WorldCommitRef;
use molten_core::world_head::WorldBranchClass;
use molten_core::world_head::WorldHeadAuthorityObservation;
use molten_core::world_head::WorldHeadClaimRef;
use molten_core::world_head::WorldHeadCurrentnessClass;
use molten_core::world_head::WorldHeadState;
use molten_core::world_head::WorldHeadStatementRef;
use molten_core::world_head::WorldHeadTransitionPlan;

use super::*;

pub fn seed(root: &DirectoryRoot, policy_ref: &WorldHeadPolicyRef) -> TestResult {
    let storage = root.namespace(NamespaceKind::Storage).map_err(|err| fail("storage", err))?;
    let mut heads = LocalWorldHeadStore::open(&storage).map_err(|err| fail("head store", err))?;
    let state = WorldHeadState {
        branch_id: WorldBranchId::new("release").map_err(|err| fail("branch", err))?,
        branch_class: WorldBranchClass::Candidate,
        head: WorldCommitRef::new(reference("active")).map_err(|err| fail("head", err))?,
        generation: 1,
        policy_ref: policy_ref.clone(),
    };
    let claim_ref = WorldHeadClaimRef::new(reference("seed-claim")).map_err(|err| fail("claim", err))?;
    let plan = WorldHeadTransitionPlan {
        claim_ref: claim_ref.clone(),
        before: None,
        after: state,
        choregraph_before_identity: None,
        choregraph_after_identity: reference("seed-choregraph"),
        currentness: WorldHeadCurrentnessClass::RelativeToObservedStore,
    };
    let statement_ref =
        WorldHeadStatementRef::new(reference("seed-statement")).map_err(|err| fail("statement", err))?;
    let receipt = canonical_world_head_transition_receipt(&WorldHeadTransitionReceiptInput {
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
            Ok(WorldHeadFreshAdmission {
                authentication_passed: true,
                authority: WorldHeadAuthorityObservation {
                    authority_ref: seed_authority.clone(),
                    policy_ref: policy_ref.clone(),
                    admitted: true,
                    observed_generation: 0,
                },
            })
        })
        .map_err(|err| fail("seed", err))?;
    Ok(())
}

pub fn assert_unchanged(root: &DirectoryRoot) -> TestResult {
    let storage = root.namespace(NamespaceKind::Storage).map_err(|err| fail("storage", err))?;
    let store = LocalWorldPromotionStore::open(&storage).map_err(|err| fail("store", err))?;
    assert!(store.list_reservations().map_err(|err| fail("reservations", err))?.is_empty());
    let branch = WorldBranchId::new("release").map_err(|err| fail("branch", err))?;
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

use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) const CURRENT_GENERATION: u64 = 1;
pub(super) const NEXT_GENERATION: u64 = 2;
pub(super) const MERGE_GENERATION: u64 = 3;
pub(super) const EXPECTED_CONFLICT_MEMBERS: usize = 2;
const SIGNATURE_THRESHOLD: usize = 1;

pub(super) fn reference(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

pub(super) fn commit(label: &str) -> crate::world_commit::WorldCommitRef {
    crate::world_commit::WorldCommitRef::new(reference(label)).expect("world commit ref")
}

pub(super) fn policy_ref() -> WorldHeadPolicyRef {
    WorldHeadPolicyRef::new(reference("world-head-policy")).expect("policy ref")
}

pub(super) fn branch() -> TipBranchId {
    TipBranchId::new("main").expect("branch")
}

pub(super) fn history() -> Vec<TipCommitHistoryNode> {
    vec![
        TipCommitHistoryNode {
            commit: commit("root"),
            parents: Vec::new(),
        },
        TipCommitHistoryNode {
            commit: commit("left"),
            parents: vec![commit("root")],
        },
        TipCommitHistoryNode {
            commit: commit("right"),
            parents: vec![commit("root")],
        },
        TipCommitHistoryNode {
            commit: commit("merge"),
            parents: vec![commit("left"), commit("right")],
        },
    ]
}

pub(super) fn policy() -> TipPolicy {
    TipPolicy {
        policy_ref: policy_ref(),
        allowed_branch_classes: std::collections::BTreeSet::from([TipBranchClass::Local]),
        allowed_purposes: std::collections::BTreeSet::from([
            TipPurpose::Create,
            TipPurpose::Advance,
            TipPurpose::Merge,
            TipPurpose::Recovery,
        ]),
        allowed_signer_roles: std::collections::BTreeSet::from([TipSignerRole::Maintainer, TipSignerRole::Recovery]),
        signature_threshold: SIGNATURE_THRESHOLD,
        max_conflicts: MAX_WORLD_HEAD_CONFLICTS,
        allow_recovery: true,
        require_independent_recovery_currentness: true,
    }
}

fn authentication() -> TipAuthenticationObservation {
    TipAuthenticationObservation {
        statement_ref: WorldHeadStatementRef::new(reference("statement")).expect("statement ref"),
        decision_ref: WorldHeadAuthenticationDecisionRef::new(reference("authentication-decision"))
            .expect("authentication decision ref"),
        passed: true,
        purpose_matches: true,
        policy_matches: true,
        signers: vec![TipSignerObservation {
            key_identity_ref: reference("key"),
            role: Some(TipSignerRole::Maintainer),
            authenticated: true,
            current: true,
            revoked: false,
            authority_admitted: true,
        }],
    }
}

fn authority(generation: u64) -> TipAuthorityObservation {
    TipAuthorityObservation {
        authority_ref: WorldHeadAuthorityRef::new(reference("authority")).expect("authority ref"),
        policy_ref: policy_ref(),
        admitted: true,
        observed_generation: generation,
    }
}

fn currentness() -> TipCurrentnessObservation {
    TipCurrentnessObservation {
        durable_generation_observed: true,
        independent_ref: None,
    }
}

pub(super) fn advance_request() -> TipPlanRequest {
    TipPlanRequest {
        claim_ref: WorldHeadClaimRef::new(reference("advance-claim")).expect("claim ref"),
        claim: TipClaim {
            branch_id: branch(),
            branch_class: TipBranchClass::Local,
            expected_head: Some(commit("root")),
            successor_head: commit("left"),
            expected_generation: CURRENT_GENERATION,
            successor_generation: NEXT_GENERATION,
            purpose: TipPurpose::Advance,
            policy_ref: policy_ref(),
            source_heads: Vec::new(),
        },
        current: Some(TipState {
            branch_id: branch(),
            branch_class: TipBranchClass::Local,
            head: commit("root"),
            generation: CURRENT_GENERATION,
            policy_ref: policy_ref(),
        }),
        history: history(),
        policy: policy(),
        authentication: authentication(),
        authority: authority(CURRENT_GENERATION),
        currentness: currentness(),
        bounds: TipBounds::standard(),
    }
}

pub(super) fn admitted(request: &TipPlanRequest) -> TipTransitionPlan {
    match plan_tip_transition(request) {
        TipDecision::Admitted(plan) => plan,
        decision => panic!("expected admitted plan, got {decision:?}"),
    }
}

pub(super) fn denied_issues(request: &TipPlanRequest) -> Vec<TipError> {
    match plan_tip_transition(request) {
        TipDecision::Denied(issues) => issues,
        decision => panic!("expected denial, got {decision:?}"),
    }
}

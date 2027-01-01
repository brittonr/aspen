#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const VALIDATION_STAGE_COUNT: usize = 6;
const FIXED_ISSUE_CAPACITY: usize = 8;
const SIGNER_FIXED_ISSUE_CAPACITY: usize = 5;
const MINIMUM_MERGE_SOURCE_COUNT: usize = 2;

pub(super) fn validate_request(request: &super::WorldHeadPlanRequest) -> Vec<super::WorldHeadIssue> {
    let mut issues = Vec::with_capacity(VALIDATION_STAGE_COUNT.saturating_mul(FIXED_ISSUE_CAPACITY));
    issues.extend(validate_bounds(request));
    issues.extend(validate_policy_and_claim(request));
    issues.extend(validate_generation(request));
    issues.extend(validate_authentication(request));
    issues.extend(validate_authority_currentness(request));
    issues.extend(validate_ancestry(request));
    issues
}

fn validate_bounds(request: &super::WorldHeadPlanRequest) -> Vec<super::WorldHeadIssue> {
    let mut issues = Vec::with_capacity(FIXED_ISSUE_CAPACITY);
    if request.bounds.max_history_nodes == 0 {
        issues.push(super::WorldHeadIssue::InvalidBounds(super::WorldHeadBound::MaxHistoryNodes));
    }
    if request.bounds.max_parents_per_commit == 0 {
        issues.push(super::WorldHeadIssue::InvalidBounds(super::WorldHeadBound::MaxParentsPerCommit));
    }
    if request.bounds.max_signers == 0 {
        issues.push(super::WorldHeadIssue::InvalidBounds(super::WorldHeadBound::MaxSigners));
    }
    if request.bounds.max_conflicts == 0 {
        issues.push(super::WorldHeadIssue::InvalidBounds(super::WorldHeadBound::MaxConflicts));
    }
    if request.policy.signature_threshold == 0 || request.policy.signature_threshold > request.bounds.max_signers {
        issues.push(super::WorldHeadIssue::InvalidBounds(super::WorldHeadBound::SignatureThreshold));
    }
    if request.policy.max_conflicts == 0 || request.policy.max_conflicts > request.bounds.max_conflicts {
        issues.push(super::WorldHeadIssue::InvalidBounds(super::WorldHeadBound::PolicyMaxConflicts));
    }
    issues
}

fn validate_policy_and_claim(request: &super::WorldHeadPlanRequest) -> Vec<super::WorldHeadIssue> {
    let mut issues = Vec::with_capacity(FIXED_ISSUE_CAPACITY);
    if request.claim.policy_ref != request.policy.policy_ref {
        issues.push(super::WorldHeadIssue::PolicyMismatch);
    }
    if !request.policy.allowed_branch_classes.contains(&request.claim.branch_class) {
        issues.push(super::WorldHeadIssue::BranchClassMismatch);
    }
    if !request.policy.allowed_purposes.contains(&request.claim.purpose) {
        issues.push(super::WorldHeadIssue::PurposeDenied);
    }
    if request.claim.purpose == super::WorldHeadPurpose::Recovery && !request.policy.allow_recovery {
        issues.push(super::WorldHeadIssue::RecoveryDenied);
    }
    match (&request.current, request.claim.purpose) {
        (None, super::WorldHeadPurpose::Create) => {}
        (Some(_), super::WorldHeadPurpose::Create) => {
            issues.push(super::WorldHeadIssue::CurrentHeadUnexpected);
        }
        (None, _) => issues.push(super::WorldHeadIssue::CurrentHeadRequired),
        (Some(current), _) => {
            if current.branch_id != request.claim.branch_id {
                issues.push(super::WorldHeadIssue::BranchMismatch);
            }
            if current.branch_class != request.claim.branch_class {
                issues.push(super::WorldHeadIssue::BranchClassMismatch);
            }
            if current.policy_ref != request.claim.policy_ref {
                issues.push(super::WorldHeadIssue::PolicyMismatch);
            }
        }
    }
    issues
}

fn validate_generation(request: &super::WorldHeadPlanRequest) -> Vec<super::WorldHeadIssue> {
    let mut issues = Vec::with_capacity(FIXED_ISSUE_CAPACITY);
    let Some(next_generation) = request.claim.expected_generation.checked_add(1) else {
        issues.push(super::WorldHeadIssue::GenerationOverflow);
        return issues;
    };
    if request.claim.successor_generation < next_generation {
        issues.push(super::WorldHeadIssue::RepeatedGeneration);
    } else if request.claim.successor_generation > next_generation {
        issues.push(super::WorldHeadIssue::SkippedGeneration);
    }

    if request.claim.purpose == super::WorldHeadPurpose::Create {
        if request.claim.expected_head.is_some() {
            issues.push(super::WorldHeadIssue::CurrentHeadUnexpected);
        }
        if request.claim.expected_generation != 0 {
            issues.push(super::WorldHeadIssue::SkippedGeneration);
        }
        return issues;
    }

    let Some(current) = request.current.as_ref() else {
        return issues;
    };
    let Some(expected_head) = request.claim.expected_head.as_ref() else {
        issues.push(super::WorldHeadIssue::ExpectedHeadMissing);
        return issues;
    };
    if expected_head != &current.head {
        issues.push(super::WorldHeadIssue::StaleExpectedHead);
    }
    if request.claim.expected_generation < current.generation {
        issues.push(super::WorldHeadIssue::OldGeneration);
    } else if request.claim.expected_generation > current.generation {
        issues.push(super::WorldHeadIssue::SkippedGeneration);
    }
    issues
}

fn validate_authentication(request: &super::WorldHeadPlanRequest) -> Vec<super::WorldHeadIssue> {
    let capacity = request.bounds.max_signers.saturating_add(SIGNER_FIXED_ISSUE_CAPACITY);
    let mut issues = Vec::with_capacity(capacity);
    let observation = &request.authentication;
    if !observation.passed {
        issues.push(super::WorldHeadIssue::AuthenticationDenied);
    }
    if !observation.purpose_matches {
        issues.push(super::WorldHeadIssue::AuthenticationPurposeMismatch);
    }
    if !observation.policy_matches {
        issues.push(super::WorldHeadIssue::AuthenticationPolicyMismatch);
    }
    if observation.signers.len() > request.bounds.max_signers {
        issues.push(super::WorldHeadIssue::SignerLimitExceeded);
    }

    let mut seen = alloc::collections::BTreeSet::new();
    let mut admitted = 0_usize;
    for signer in &observation.signers {
        if seen.len() >= request.bounds.max_signers {
            issues.push(super::WorldHeadIssue::SignerLimitExceeded);
            break;
        }
        if !seen.insert(signer.key_identity_ref.as_str()) {
            issues.push(super::WorldHeadIssue::DuplicateSigner);
            continue;
        }
        let mut is_signer_admitted = true;
        if !signer.authenticated {
            issues.push(super::WorldHeadIssue::AuthenticationDenied);
            is_signer_admitted = false;
        }
        if !signer.role.is_some_and(|role| request.policy.allowed_signer_roles.contains(&role)) {
            issues.push(super::WorldHeadIssue::UnknownSignerRole);
            is_signer_admitted = false;
        }
        if !signer.current {
            issues.push(super::WorldHeadIssue::SignerNotCurrent);
            is_signer_admitted = false;
        }
        if signer.revoked {
            issues.push(super::WorldHeadIssue::SignerRevoked);
            is_signer_admitted = false;
        }
        if !signer.authority_admitted {
            issues.push(super::WorldHeadIssue::SignerAuthorityDenied);
            is_signer_admitted = false;
        }
        if is_signer_admitted {
            admitted = admitted.saturating_add(1);
        }
    }
    if admitted < request.policy.signature_threshold {
        issues.push(super::WorldHeadIssue::SignerThresholdMiss);
    }
    issues
}

fn validate_authority_currentness(request: &super::WorldHeadPlanRequest) -> Vec<super::WorldHeadIssue> {
    let mut issues = Vec::with_capacity(FIXED_ISSUE_CAPACITY);
    if !request.authority.admitted {
        issues.push(super::WorldHeadIssue::AuthorityDenied);
    }
    if request.authority.policy_ref != request.claim.policy_ref {
        issues.push(super::WorldHeadIssue::AuthorityPolicyMismatch);
    }
    if request.authority.observed_generation != request.claim.expected_generation {
        issues.push(super::WorldHeadIssue::AuthorityGenerationMismatch);
    }
    if !request.currentness.durable_generation_observed {
        issues.push(super::WorldHeadIssue::DurableGenerationUnavailable);
    }
    if request.claim.purpose == super::WorldHeadPurpose::Recovery
        && request.policy.require_independent_recovery_currentness
        && request.currentness.independent_ref.is_none()
    {
        issues.push(super::WorldHeadIssue::IndependentCurrentnessRequired);
    }
    issues
}

fn validate_ancestry(request: &super::WorldHeadPlanRequest) -> Vec<super::WorldHeadIssue> {
    let mut issues = Vec::with_capacity(FIXED_ISSUE_CAPACITY);
    let successor = request.history.iter().find(|node| node.commit == request.claim.successor_head);
    let Some(successor) = successor else {
        issues.push(super::WorldHeadIssue::SuccessorMissing);
        return issues;
    };
    match request.claim.purpose {
        super::WorldHeadPurpose::Create | super::WorldHeadPurpose::Recovery => {}
        super::WorldHeadPurpose::Advance => {
            let Some(expected) = request.claim.expected_head.as_ref() else {
                issues.push(super::WorldHeadIssue::ExpectedHeadMissing);
                return issues;
            };
            if !successor.parents.contains(expected) {
                issues.push(super::WorldHeadIssue::UnrelatedSuccessor);
            }
            if !request.claim.source_heads.is_empty() {
                issues.push(super::WorldHeadIssue::MergeSourceMissing);
            }
        }
        super::WorldHeadPurpose::Merge => {
            let unique = request.claim.source_heads.iter().collect::<alloc::collections::BTreeSet<_>>();
            if unique.len() != request.claim.source_heads.len() {
                issues.push(super::WorldHeadIssue::DuplicateMergeSource);
            }
            if unique.len() < MINIMUM_MERGE_SOURCE_COUNT {
                issues.push(super::WorldHeadIssue::MergeNeedsMultipleSources);
            }
            let is_expected_present =
                request.claim.expected_head.as_ref().is_some_and(|expected| unique.contains(expected));
            if !is_expected_present || unique.iter().any(|source| !successor.parents.contains(source)) {
                issues.push(super::WorldHeadIssue::MergeSourceMissing);
            }
        }
    }
    issues
}

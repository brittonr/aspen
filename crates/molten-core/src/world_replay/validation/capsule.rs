use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub fn validate_playback_pod(capsule: &PlaybackPod, bounds: &PlaybackBounds) -> Vec<PlaybackIssue> {
    let mut issues = Vec::with_capacity(bounds.max_diagnostics);
    if capsule.schema != WORLD_REPLAY_CAPSULE_SCHEMA {
        issues.push(PlaybackIssue::InvalidSchema("capsule"));
    }
    if !super::valid_reference(&capsule.capsule_ref) {
        issues.push(PlaybackIssue::InvalidReference("capsule-ref"));
    }
    if !super::valid_reference(&capsule.trace_ref) {
        issues.push(PlaybackIssue::InvalidReference("capsule-trace-ref"));
    }
    issues.extend(super::validate_playback_profile(&capsule.profile));
    if capsule.non_claims != playback_non_claims() {
        issues.push(PlaybackIssue::InvalidText("capsule-non-claims"));
    }
    if capsule.members.len() > bounds.max_members {
        issues.push(PlaybackIssue::MemberLimitExceeded);
    }
    issues.extend(validate_members(capsule, bounds));
    match identify_playback_capsule(capsule) {
        Ok(identity) if identity != capsule.capsule_ref => {
            issues.push(PlaybackIssue::CapsuleIdentityMismatch);
        }
        Err(issue) => issues.push(issue),
        Ok(_) => {}
    }
    super::bounded_sorted_issues(issues, bounds.max_diagnostics)
}

pub fn validate_playback_plan(plan: &PlaybackBlueprint) -> Vec<PlaybackIssue> {
    let mut issues = Vec::with_capacity(MAX_WORLD_REPLAY_DIAGNOSTICS);
    if plan.schema != WORLD_REPLAY_PLAN_SCHEMA {
        issues.push(PlaybackIssue::InvalidSchema("plan"));
    }
    if !super::valid_reference(&plan.plan_ref) {
        issues.push(PlaybackIssue::InvalidReference("plan-ref"));
    }
    if !super::valid_reference(&plan.trace_ref) || !super::valid_reference(&plan.capsule_ref) {
        issues.push(PlaybackIssue::InvalidReference("plan-input-ref"));
    }
    if !super::valid_reference(&plan.inventory_ref) || !super::valid_reference(&plan.ledger_ref) {
        issues.push(PlaybackIssue::InvalidReference("plan-boundary-ref"));
    }
    if !plan.current_admission_required {
        issues.push(PlaybackIssue::InvalidText("current-admission-required"));
    }
    if plan.non_claims != playback_non_claims() {
        issues.push(PlaybackIssue::InvalidText("plan-non-claims"));
    }
    match identify_playback_plan(plan) {
        Ok(identity) if identity != plan.plan_ref => issues.push(PlaybackIssue::PlanIdentityMismatch),
        Err(issue) => issues.push(issue),
        Ok(_) => {}
    }
    super::bounded_sorted_issues(issues, MAX_WORLD_REPLAY_DIAGNOSTICS)
}

fn validate_members(capsule: &PlaybackPod, bounds: &PlaybackBounds) -> Vec<PlaybackIssue> {
    let mut issues = Vec::with_capacity(bounds.max_diagnostics);
    let mut prior_ref: Option<&str> = None;
    let mut seen = alloc::collections::BTreeSet::new();
    let mut total_bytes = 0_u64;
    for member in &capsule.members {
        if let Some(prior_ref) = prior_ref
            && prior_ref > member.object_ref.as_str()
        {
            issues.push(PlaybackIssue::NonCanonicalMemberOrder);
        }
        prior_ref = Some(&member.object_ref);
        if !seen.insert(member.object_ref.as_str()) {
            issues.push(PlaybackIssue::DuplicateMember(member.object_ref.clone()));
        }
        issues.extend(validate_member(member, bounds));
        total_bytes = match total_bytes.checked_add(member.length_bytes) {
            Some(value) => value,
            None => {
                issues.push(PlaybackIssue::TotalByteLimitExceeded);
                bounds.max_total_bytes
            }
        };
    }
    if total_bytes > bounds.max_total_bytes {
        issues.push(PlaybackIssue::TotalByteLimitExceeded);
    }
    issues
}

fn validate_member(member: &PlaybackPodMember, bounds: &PlaybackBounds) -> Vec<PlaybackIssue> {
    let mut issues = Vec::with_capacity(MAX_WORLD_REPLAY_DIAGNOSTICS);
    if !super::valid_reference(&member.object_ref) {
        issues.push(PlaybackIssue::InvalidReference("capsule-member-ref"));
    }
    if member.roles.is_empty() {
        issues.push(PlaybackIssue::EmptyMemberRoles(member.object_ref.clone()));
    }
    if member.roles.len() > MAX_WORLD_REPLAY_ROLES_PER_MEMBER {
        issues.push(PlaybackIssue::TooManyMemberRoles(member.object_ref.clone()));
    }
    let mut canonical_roles = member.roles.clone();
    canonical_roles.sort();
    canonical_roles.dedup();
    if canonical_roles != member.roles {
        issues.push(PlaybackIssue::NonCanonicalMemberRoleOrder(member.object_ref.clone()));
    }
    if member.length_bytes == 0 || member.length_bytes > bounds.max_member_bytes {
        issues.push(PlaybackIssue::MemberByteLimitExceeded(member.object_ref.clone()));
    }
    if let PlaybackMemberProtection::Ciphertext { descriptor_ref } = &member.protection
        && !super::valid_reference(descriptor_ref)
    {
        issues.push(PlaybackIssue::InvalidMemberProtection(member.object_ref.clone()));
    }
    issues.extend(validate_codec_role(member));
    issues
}

fn validate_codec_role(member: &PlaybackPodMember) -> Vec<PlaybackIssue> {
    let mut issues = Vec::with_capacity(MAX_WORLD_REPLAY_DIAGNOSTICS);
    if member.codec == PlaybackMemberCodec::ContentManifestV1
        && !member.roles.contains(&PlaybackPodMemberRole::ContentManifest)
    {
        issues.push(PlaybackIssue::InvalidText("content-manifest-codec-role"));
    }
    if member.codec == PlaybackMemberCodec::SealedReproductionBundleV1
        && !member.roles.contains(&PlaybackPodMemberRole::SealedReproductionBundle)
    {
        issues.push(PlaybackIssue::InvalidText("sealed-reproduction-codec-role"));
    }
    issues
}

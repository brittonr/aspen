use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.fabric_membership.membership_views]
// r[impl molten.fabric_membership.locality]
pub fn validate_membership_view(
    profile: &MembershipSourceProfile,
    view: &MembershipView,
    descriptors: &[NodeDescriptor],
    now_ticks: u64,
    required_compatibility_ref: &str,
) -> Result<AdmittedMembershipView, Vec<MembershipIssue>> {
    let mut issues = validate_source_profile(profile);
    validate_view_shape(profile, view, now_ticks, &mut issues);
    if !crate::fabric::valid_blake3_ref(required_compatibility_ref) {
        issues.push(MembershipIssue::MalformedRef("required-compatibility-ref"));
    }
    if descriptors.len() > MAX_MEMBERSHIP_ITEMS {
        issues.push(MembershipIssue::CollectionLimitExceeded("node-descriptors"));
    }

    let mut descriptor_map = alloc::collections::BTreeMap::new();
    for descriptor in descriptors {
        validate_descriptor(descriptor, required_compatibility_ref, &mut issues);
        if descriptor_map.insert(descriptor.node_id.clone(), descriptor.clone()).is_some() {
            issues.push(MembershipIssue::DuplicateValue("descriptor-node-id"));
        }
    }
    for member in &view.members {
        validate_member(member, &mut issues);
        match descriptor_map.get(&member.node_id) {
            None => issues.push(MembershipIssue::DescriptorMissing(member.node_id.clone())),
            Some(descriptor) => {
                if descriptor.node_id != member.node_id {
                    issues.push(MembershipIssue::DescriptorIdentityMismatch(member.node_id.clone()));
                }
                if descriptor.descriptor_ref != member.descriptor_ref {
                    issues.push(MembershipIssue::DescriptorRefMismatch(member.node_id.clone()));
                }
            }
        }
    }
    if descriptor_map.len() != view.members.len() {
        issues.push(MembershipIssue::DescriptorIdentityMismatch("view-descriptor-set".to_string()));
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    debug_assert_eq!(descriptor_map.len(), view.members.len());
    debug_assert!(!view.members.is_empty());
    Ok(AdmittedMembershipView {
        profile: profile.clone(),
        view: view.clone(),
        descriptors: descriptor_map,
    })
}

pub fn validate_source_profile(profile: &MembershipSourceProfile) -> Vec<MembershipIssue> {
    let mut issues = Vec::new();
    if profile.schema != MEMBERSHIP_SOURCE_PROFILE_SCHEMA {
        issues.push(MembershipIssue::SchemaMismatch("membership-source-profile"));
    }
    validate_token(crate::shared::FieldTag("profile-id"), &profile.profile_id, &mut issues);
    validate_ref(crate::shared::FieldTag("profile-ref"), &profile.profile_ref, &mut issues);
    validate_token(crate::shared::FieldTag("authority-scope"), &profile.authority_scope, &mut issues);
    if profile.max_view_age_ticks == 0 {
        issues.push(MembershipIssue::ZeroFreshnessWindow);
    }
    validate_membership_non_claims(&profile.non_claims, &mut issues);
    if matches!(profile.provider_kind, MembershipProviderKind::DeterministicSimulation)
        && profile.authority_strength > MembershipAuthorityStrength::OperatorDeclared
    {
        issues.push(MembershipIssue::SourceAuthorityOverclaim);
    }
    issues
}

fn validate_view_shape(
    profile: &MembershipSourceProfile,
    view: &MembershipView,
    now_ticks: u64,
    issues: &mut impl VecSink<MembershipIssue>,
) {
    if view.schema != MEMBERSHIP_VIEW_SCHEMA {
        issues.push_item(MembershipIssue::SchemaMismatch("membership-view"));
    }
    validate_token(crate::shared::FieldTag("view-id"), &view.view_id, issues);
    if view.epoch == 0 {
        issues.push_item(MembershipIssue::ZeroEpoch);
    }
    if view.source_profile_ref != profile.profile_ref {
        issues.push_item(MembershipIssue::SourceProfileMismatch);
    }
    validate_view_refs_and_freshness(profile, view, now_ticks, issues);
    if view.members.is_empty() || view.members.len() > MAX_MEMBERSHIP_ITEMS {
        issues.push_item(MembershipIssue::CollectionLimitExceeded("membership-members"));
    }
    if !strictly_ordered_by(&view.members, |member| member.node_id.as_str()) {
        issues.push_item(MembershipIssue::MembersNotStrictlyOrdered);
    }
}

fn validate_view_refs_and_freshness(
    profile: &MembershipSourceProfile,
    view: &MembershipView,
    now_ticks: u64,
    issues: &mut impl VecSink<MembershipIssue>,
) {
    for (field, value) in [
        ("source-evidence-ref", view.source_evidence_ref.as_str()),
        ("authority-ref", view.authority_ref.as_str()),
        ("eligibility-policy-ref", view.eligibility_policy_ref.as_str()),
    ] {
        validate_ref(crate::shared::FieldTag(field), value, issues);
    }
    if view.observed_at_ticks > now_ticks {
        issues.push_item(MembershipIssue::ObservationFromFuture);
    }
    if view.valid_until_ticks < view.observed_at_ticks {
        issues.push_item(MembershipIssue::FreshnessWindowInvalid);
    }
    let age = now_ticks.saturating_sub(view.observed_at_ticks);
    if now_ticks > view.valid_until_ticks || age > profile.max_view_age_ticks {
        issues.push_item(MembershipIssue::StaleView);
    }
}

fn validate_descriptor(
    descriptor: &NodeDescriptor,
    required_compatibility_ref: &str,
    issues: &mut impl VecSink<MembershipIssue>,
) {
    if descriptor.schema != NODE_DESCRIPTOR_SCHEMA {
        issues.push_item(MembershipIssue::SchemaMismatch("node-descriptor"));
    }
    validate_token(crate::shared::FieldTag("node-id"), &descriptor.node_id, issues);
    validate_ref(crate::shared::FieldTag("descriptor-ref"), &descriptor.descriptor_ref, issues);
    validate_ref(crate::shared::FieldTag("compatibility-ref"), &descriptor.compatibility_ref, issues);
    if descriptor.compatibility_ref != required_compatibility_ref {
        issues.push_item(MembershipIssue::CompatibilityMismatch(descriptor.node_id.clone()));
    }
    validate_descriptor_labels(descriptor, issues);
    validate_descriptor_features(descriptor, issues);
}

fn validate_descriptor_labels(descriptor: &NodeDescriptor, issues: &mut impl VecSink<MembershipIssue>) {
    if descriptor.labels.len() > MAX_MEMBERSHIP_ITEMS {
        issues.push_item(MembershipIssue::CollectionLimitExceeded("node-labels"));
    }
    if !strictly_ordered_by(&descriptor.labels, |label| label.key.as_str()) {
        issues.push_item(MembershipIssue::LabelsNotStrictlyOrdered(descriptor.node_id.clone()));
    }
    for label in &descriptor.labels {
        validate_token(crate::shared::FieldTag("label-key"), &label.key, issues);
        validate_token(crate::shared::FieldTag("label-value"), &label.value, issues);
        validate_ref(crate::shared::FieldTag("label-evidence-ref"), &label.evidence_ref, issues);
    }
}

fn validate_descriptor_features(descriptor: &NodeDescriptor, issues: &mut impl VecSink<MembershipIssue>) {
    if descriptor.runtime_features.len() > MAX_MEMBERSHIP_ITEMS {
        issues.push_item(MembershipIssue::CollectionLimitExceeded("runtime-features"));
    }
    if !strictly_ordered_by(&descriptor.runtime_features, String::as_str) {
        issues.push_item(MembershipIssue::FeaturesNotStrictlyOrdered(descriptor.node_id.clone()));
    }
    for feature in &descriptor.runtime_features {
        validate_token(crate::shared::FieldTag("runtime-feature"), feature, issues);
    }
}

fn validate_member(member: &MembershipMember, issues: &mut impl VecSink<MembershipIssue>) {
    validate_token(crate::shared::FieldTag("member-node-id"), &member.node_id, issues);
    validate_ref(crate::shared::FieldTag("member-descriptor-ref"), &member.descriptor_ref, issues);
    validate_ref(crate::shared::FieldTag("member-eligibility-ref"), &member.eligibility_ref, issues);
}

fn validate_membership_non_claims(claims: &[MembershipNonClaim], issues: &mut impl VecSink<MembershipIssue>) {
    if claims.len() > MAX_MEMBERSHIP_ITEMS {
        issues.push_item(MembershipIssue::CollectionLimitExceeded("membership-non-claims"));
    }
    let supplied = claims.iter().copied().collect::<alloc::collections::BTreeSet<_>>();
    if supplied.len() != claims.len() {
        issues.push_item(MembershipIssue::DuplicateValue("membership-non-claim"));
    }
    issues.extend_items(
        REQUIRED_MEMBERSHIP_NON_CLAIMS
            .into_iter()
            .filter(|required| !supplied.contains(required))
            .map(|required| MembershipIssue::MissingNonClaim(required.as_str())),
    );
}

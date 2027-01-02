use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum FailureObservationClass {
    Unknown,
    Reachable,
    Recovered,
    Suspected,
    Unavailable,
}

impl FailureObservationClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Reachable => "reachable",
            Self::Suspected => "suspected",
            Self::Unavailable => "unavailable",
            Self::Recovered => "recovered",
            Self::Unknown => "unknown",
        }
    }

    const fn precedence(self) -> u8 {
        self as u8
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailureDetectorProfile {
    pub profile_id: String,
    pub profile_ref: String,
    pub time_basis_ref: String,
    pub max_observation_age_ticks: u64,
    pub non_claims: Vec<FailureNonClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailureObservation {
    pub schema: String,
    pub subject_node_id: String,
    pub detector_profile_ref: String,
    pub class: FailureObservationClass,
    pub observed_at_ticks: u64,
    pub valid_until_ticks: u64,
    pub confidence_basis_points: u16,
    pub supporting_event_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReducedFailureObservation {
    pub subject_node_id: String,
    pub class: FailureObservationClass,
    pub observed_at_ticks: u64,
    pub detector_profile_ref: String,
}

/// Reduce failure observations to one per subject without depending on input order.
///
/// Raw ticks are compared only between observations whose detector profiles share one
/// `time_basis_ref`: within a basis the latest observation wins, ties broken by class precedence
/// and then detector profile ref. Ticks from distinct bases are never compared; across bases the
/// most severe class wins, ties broken by the smallest time basis ref.
// r[impl molten.fabric_membership.failure_detector]
// r[impl molten.fabric_membership.healthy_first_placement_and_time_basis_reduction]
pub fn reduce_failure_observations(
    view: &AdmittedMembershipView,
    profiles: &[FailureDetectorProfile],
    observations: &[FailureObservation],
    now_ticks: u64,
) -> Result<alloc::collections::BTreeMap<String, ReducedFailureObservation>, Vec<MembershipIssue>> {
    let mut issues = Vec::new();
    let profile_map = validate_detector_profiles(profiles, &mut issues);
    let member_ids = view
        .view
        .members
        .iter()
        .map(|member| member.node_id.as_str())
        .collect::<alloc::collections::BTreeSet<_>>();
    for observation in observations {
        validate_observation(observation, &profile_map, &member_ids, now_ticks, &mut issues);
    }
    let per_basis = observations
        .iter()
        .filter_map(|observation| {
            let profile = profile_map.get(observation.detector_profile_ref.as_str())?;
            Some(((observation.subject_node_id.as_str(), profile.time_basis_ref.as_str()), observation))
        })
        .fold(alloc::collections::BTreeMap::new(), keep_highest_basis_rank);
    // `per_basis` iterates by (subject, time basis), so equal-severity ties keep the smallest basis.
    let reduced = per_basis.into_iter().fold(alloc::collections::BTreeMap::new(), keep_most_severe_class);
    debug_assert!(reduced.len() <= observations.len());
    debug_assert!(reduced.len() <= member_ids.len() || !issues.is_empty());
    if issues.is_empty() { Ok(reduced) } else { Err(issues) }
}

/// Keeps, per (subject, time basis), the observation with the highest `same_basis_rank`; an equal
/// rank keeps the earlier observation.
fn keep_highest_basis_rank<'a>(
    mut per_basis: alloc::collections::BTreeMap<(&'a str, &'a str), &'a FailureObservation>,
    (key, observation): ((&'a str, &'a str), &'a FailureObservation),
) -> alloc::collections::BTreeMap<(&'a str, &'a str), &'a FailureObservation> {
    match per_basis.get(&key) {
        Some(current) if same_basis_rank(current) >= same_basis_rank(observation) => {}
        Some(_) | None => {
            per_basis.insert(key, observation);
        }
    }
    per_basis
}

/// Keeps, per subject, the most severe class; an equal class keeps the earlier entry.
fn keep_most_severe_class(
    mut reduced: alloc::collections::BTreeMap<String, ReducedFailureObservation>,
    ((subject, _), observation): ((&str, &str), &FailureObservation),
) -> alloc::collections::BTreeMap<String, ReducedFailureObservation> {
    match reduced.get(subject) {
        Some(current) if current.class.precedence() >= observation.class.precedence() => {}
        Some(_) | None => {
            reduced.insert(subject.to_string(), ReducedFailureObservation {
                subject_node_id: observation.subject_node_id.clone(),
                class: observation.class,
                observed_at_ticks: observation.observed_at_ticks,
                detector_profile_ref: observation.detector_profile_ref.clone(),
            });
        }
    }
    reduced
}

/// Total order of observations sharing one subject and time basis; the reduced fields are all
/// part of the key, so equal ranks reduce to identical output.
fn same_basis_rank(observation: &FailureObservation) -> (u64, u8, &str) {
    (
        observation.observed_at_ticks,
        observation.class.precedence(),
        observation.detector_profile_ref.as_str(),
    )
}

fn validate_detector_profiles<'a>(
    profiles: &'a [FailureDetectorProfile],
    issues: &mut impl VecSink<MembershipIssue>,
) -> alloc::collections::BTreeMap<&'a str, &'a FailureDetectorProfile> {
    let mut profile_map = alloc::collections::BTreeMap::new();
    if profiles.len() > MAX_MEMBERSHIP_ITEMS {
        issues.push_item(MembershipIssue::CollectionLimitExceeded("detector-profiles"));
    }
    for profile in profiles {
        validate_token(crate::shared::FieldTag("detector-profile-id"), &profile.profile_id, issues);
        validate_ref(crate::shared::FieldTag("detector-profile-ref"), &profile.profile_ref, issues);
        validate_ref(crate::shared::FieldTag("detector-time-basis-ref"), &profile.time_basis_ref, issues);
        if profile.max_observation_age_ticks == 0 {
            issues.push_item(MembershipIssue::ZeroFreshnessWindow);
        }
        validate_failure_non_claims(&profile.non_claims, issues);
        if profile_map.insert(profile.profile_ref.as_str(), profile).is_some() {
            issues.push_item(MembershipIssue::DuplicateValue("detector-profile-ref"));
        }
    }
    profile_map
}

fn validate_observation(
    observation: &FailureObservation,
    profiles: &alloc::collections::BTreeMap<&str, &FailureDetectorProfile>,
    member_ids: &alloc::collections::BTreeSet<&str>,
    now_ticks: u64,
    issues: &mut impl VecSink<MembershipIssue>,
) {
    if observation.schema != FAILURE_OBSERVATION_SCHEMA {
        issues.push_item(MembershipIssue::SchemaMismatch("failure-observation"));
    }
    validate_token(crate::shared::FieldTag("observation-subject"), &observation.subject_node_id, issues);
    if !member_ids.contains(observation.subject_node_id.as_str()) {
        issues.push_item(MembershipIssue::UnknownObservationSubject(observation.subject_node_id.clone()));
    }
    let Some(profile) = profiles.get(observation.detector_profile_ref.as_str()) else {
        issues.push_item(MembershipIssue::DetectorProfileMissing(observation.detector_profile_ref.clone()));
        return;
    };
    validate_observation_freshness_and_evidence(observation, profile, now_ticks, issues);
}

fn validate_observation_freshness_and_evidence(
    observation: &FailureObservation,
    profile: &FailureDetectorProfile,
    now_ticks: u64,
    issues: &mut impl VecSink<MembershipIssue>,
) {
    if profile.profile_ref != observation.detector_profile_ref {
        issues.push_item(MembershipIssue::DetectorProfileMismatch(observation.detector_profile_ref.clone()));
    }
    if observation.observed_at_ticks > now_ticks {
        issues.push_item(MembershipIssue::ObservationFromFuture);
    }
    let age = now_ticks.saturating_sub(observation.observed_at_ticks);
    let is_stale = observation.valid_until_ticks < observation.observed_at_ticks
        || now_ticks > observation.valid_until_ticks
        || age > profile.max_observation_age_ticks;
    if is_stale {
        issues.push_item(MembershipIssue::ObservationStale(observation.subject_node_id.clone()));
    }
    validate_observation_evidence(observation, issues);
}

fn validate_observation_evidence(observation: &FailureObservation, issues: &mut impl VecSink<MembershipIssue>) {
    if observation.confidence_basis_points > MAX_CONFIDENCE_BASIS_POINTS {
        issues.push_item(MembershipIssue::ConfidenceOutOfRange);
    }
    if observation.supporting_event_refs.is_empty() || observation.supporting_event_refs.len() > MAX_MEMBERSHIP_ITEMS {
        issues.push_item(MembershipIssue::CollectionLimitExceeded("failure-supporting-events"));
    }
    for event_ref in &observation.supporting_event_refs {
        validate_ref(crate::shared::FieldTag("failure-supporting-event-ref"), event_ref, issues);
    }
}

fn validate_failure_non_claims(claims: &[FailureNonClaim], issues: &mut impl VecSink<MembershipIssue>) {
    if claims.len() > MAX_MEMBERSHIP_ITEMS {
        issues.push_item(MembershipIssue::CollectionLimitExceeded("failure-non-claims"));
    }
    let supplied = claims.iter().copied().collect::<alloc::collections::BTreeSet<_>>();
    if supplied.len() != claims.len() {
        issues.push_item(MembershipIssue::DuplicateValue("failure-non-claim"));
    }
    issues.extend_items(
        REQUIRED_FAILURE_NON_CLAIMS
            .into_iter()
            .filter(|required| !supplied.contains(required))
            .map(|required| MembershipIssue::MissingNonClaim(required.as_str())),
    );
}

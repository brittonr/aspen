use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const MAX_RECORDS: u32 = 65_536;
const MAX_STATE_BYTES: u32 = 1_048_576;
const MAX_TOTAL_BYTES: u64 = 268_435_456;
const MAX_PARTICIPANTS: u32 = 64;
const MAX_COUNTERS: u32 = 64;
const MAX_PROGRESS_HORIZON: u64 = 1_000_000;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProfileIssue {
    OracleRefMismatch,
    BoundOutOfRange(&'static str),
    DuplicateService(String),
    DuplicateParticipant(String),
    UndeclaredService(String),
    DuplicateCounter(String),
    EmptyField(&'static str),
    MissingNonClaim(&'static str),
}

/// The identity of an oracle: BLAKE3 over `<oracle_id>.v<version>`.
pub fn oracle_ref_of(identity: &OracleIdentity) -> String {
    format!(
        "blake3:{}",
        blake3::hash(format!("{}.v{}", identity.oracle_id, identity.version).as_bytes()).to_hex()
    )
}

/// Validate a profile before any projection is admitted under it.
// r[impl molten.fabric_simulation.protocol_projection]
pub fn validate_oracle_profile(profile: &ProtocolOracleProfile) -> Vec<ProfileIssue> {
    let mut issues = alloc::collections::BTreeSet::new();
    if profile.oracle_ref != oracle_ref_of(&profile.oracle) {
        issues.insert(ProfileIssue::OracleRefMismatch);
    }
    validate_bounds(profile, &mut issues);
    for (field, is_empty) in [
        ("services", profile.services.is_empty()),
        ("participants", profile.participants.is_empty()),
        ("novelty-fields", profile.novelty_fields.is_empty()),
        ("counters", profile.counters.is_empty()),
    ] {
        if is_empty {
            issues.insert(ProfileIssue::EmptyField(field));
        }
    }
    let mut services = alloc::collections::BTreeSet::new();
    for service in &profile.services {
        if !services.insert(service.service.as_str()) {
            issues.insert(ProfileIssue::DuplicateService(service.service.clone()));
        }
        if service.safety.is_empty() {
            issues.insert(ProfileIssue::EmptyField("safety"));
        }
    }
    let mut participants = alloc::collections::BTreeSet::new();
    for participant in &profile.participants {
        if !participants.insert(participant.participant.as_str()) {
            issues.insert(ProfileIssue::DuplicateParticipant(participant.participant.clone()));
        }
        if !services.contains(participant.service.as_str()) {
            issues.insert(ProfileIssue::UndeclaredService(participant.service.clone()));
        }
    }
    let mut counters = alloc::collections::BTreeSet::new();
    for counter in &profile.counters {
        if !counters.insert(counter.name.as_str()) {
            issues.insert(ProfileIssue::DuplicateCounter(counter.name.clone()));
        }
    }
    for non_claim in PROTOCOL_ORACLE_NON_CLAIMS {
        if !profile.non_claims.iter().any(|stated| stated == non_claim) {
            issues.insert(ProfileIssue::MissingNonClaim(non_claim));
        }
    }
    debug_assert!(services.len() <= profile.services.len());
    debug_assert!(participants.len() <= profile.participants.len());
    issues.into_iter().collect()
}

fn validate_bounds(profile: &ProtocolOracleProfile, issues: &mut alloc::collections::BTreeSet<ProfileIssue>) {
    let bounds = &profile.bounds;
    for (name, is_valid) in [
        ("max-records", (1..=MAX_RECORDS).contains(&bounds.max_records)),
        ("max-state-bytes", (1..=MAX_STATE_BYTES).contains(&bounds.max_state_bytes)),
        ("max-total-bytes", (1..=MAX_TOTAL_BYTES).contains(&bounds.max_total_bytes)),
        ("state-within-total", u64::from(bounds.max_state_bytes) <= bounds.max_total_bytes),
        ("max-participants", (1..=MAX_PARTICIPANTS).contains(&bounds.max_participants)),
        ("max-counters", (1..=MAX_COUNTERS).contains(&bounds.max_counters)),
        ("participant-count", fits(profile.participants.len(), bounds.max_participants)),
        ("counter-count", fits(profile.counters.len(), bounds.max_counters)),
        ("progress-horizon", (1..=MAX_PROGRESS_HORIZON).contains(&profile.liveness.virtual_progress_horizon)),
    ] {
        if !is_valid {
            issues.insert(ProfileIssue::BoundOutOfRange(name));
        }
    }
}

fn fits(count: usize, maximum: u32) -> bool {
    u32::try_from(count).is_ok_and(|count| count <= maximum)
}

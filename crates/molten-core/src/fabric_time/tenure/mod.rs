#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod pacing;

pub use pacing::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deadline {
    pub profile_ref: String,
    pub subject_id: String,
    pub generation: u64,
    pub target: super::TimeValue,
    pub uncertainty_ticks: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeadlineStatus {
    Pending,
    Expired,
    IndeterminateWithinUncertainty,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeadlineDecision {
    pub subject_id: String,
    pub generation: u64,
    pub domain: super::TimeDomain,
    pub status: DeadlineStatus,
    pub observed_ticks: u64,
    pub target_ticks: u64,
    pub uncertainty_ticks: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum LeaseConsistency {
    LocalObservationOnly,
    FencedExclusive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeaseAction {
    Observe,
    Renew,
    AcquireExclusive,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeaseRequest {
    pub lease_id: String,
    pub owner_id: String,
    pub generation: u64,
    pub now: super::TimeValue,
    pub expires_at: super::TimeValue,
    pub uncertainty_ticks: u64,
    pub consistency: LeaseConsistency,
    pub action: LeaseAction,
    pub fencing_token: Option<u64>,
    pub previous_fencing_token: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeaseDecisionKind {
    LocallyActive,
    LocallyExpired,
    IndeterminateWithinUncertainty,
    RenewalAllowed,
    ExclusiveActionAllowed,
    DeniedWithoutFencing,
    DeniedStaleFencingToken,
    DeniedExpired,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeaseDecision {
    pub lease_id: String,
    pub owner_id: String,
    pub generation: u64,
    pub kind: LeaseDecisionKind,
    pub fencing_token: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeadlineLeaseError {
    MalformedId { field: &'static str, value: String },
    ZeroGeneration,
    StaleGeneration { expected: u64, actual: u64 },
    ProfileMismatch,
    DomainMismatch,
    UnsupportedDeadlineDomain(super::TimeDomain),
    UncertaintyLimitExceeded { actual: u64, maximum: u64 },
    InvalidRetryPolicy,
    RetryExhausted { attempt: u64, maximum: u64 },
    JitterRequired,
    JitterOutOfBounds { actual: u64, maximum: u64 },
    Arithmetic(super::TimeArithmeticError),
    Overflow,
}

// r[impl molten.fabric_time.deadline_lease]
pub fn evaluate_deadline(
    profile: &super::AdmittedTimeProfile,
    active_generation: u64,
    deadline: &Deadline,
    observed: &super::TimeValue,
) -> Result<DeadlineDecision, DeadlineLeaseError> {
    validate_deadline(profile, active_generation, deadline)?;
    super::validate_time_value(profile, observed).map_err(DeadlineLeaseError::Arithmetic)?;
    if deadline.target.domain() != observed.domain() {
        return Err(DeadlineLeaseError::DomainMismatch);
    }
    let status = classify_with_uncertainty(UncertaintyWindow {
        now: observed.ticks(),
        target: deadline.target.ticks(),
        uncertainty: deadline.uncertainty_ticks,
    });
    debug_assert_eq!(deadline.target.domain(), observed.domain());
    debug_assert_eq!(deadline.generation, active_generation);
    Ok(DeadlineDecision {
        subject_id: deadline.subject_id.clone(),
        generation: deadline.generation,
        domain: deadline.target.domain(),
        status,
        observed_ticks: observed.ticks(),
        target_ticks: deadline.target.ticks(),
        uncertainty_ticks: deadline.uncertainty_ticks,
    })
}

// r[impl molten.fabric_time.deadline_lease]
// r[impl molten.fabric_time.batch_item_atomicity_and_fenced_renew]
pub fn evaluate_lease(
    profile: &super::AdmittedTimeProfile,
    active_generation: u64,
    request: &LeaseRequest,
) -> Result<LeaseDecision, DeadlineLeaseError> {
    validate_lease_request(profile, active_generation, request)?;
    let status = classify_with_uncertainty(UncertaintyWindow {
        now: request.now.ticks(),
        target: request.expires_at.ticks(),
        uncertainty: request.uncertainty_ticks,
    });
    let kind = match (request.action, status) {
        (LeaseAction::Observe, DeadlineStatus::Pending) => LeaseDecisionKind::LocallyActive,
        (LeaseAction::Observe, DeadlineStatus::Expired) => LeaseDecisionKind::LocallyExpired,
        (_, DeadlineStatus::IndeterminateWithinUncertainty) => LeaseDecisionKind::IndeterminateWithinUncertainty,
        (LeaseAction::Renew, DeadlineStatus::Pending) => classify_lease_renewal(request),
        (LeaseAction::Renew, DeadlineStatus::Expired) | (LeaseAction::AcquireExclusive, DeadlineStatus::Expired) => {
            LeaseDecisionKind::DeniedExpired
        }
        (LeaseAction::AcquireExclusive, DeadlineStatus::Pending) => classify_exclusive_lease(request),
    };
    debug_assert_eq!(request.generation, active_generation);
    debug_assert_eq!(request.now.domain(), request.expires_at.domain());
    Ok(LeaseDecision {
        lease_id: request.lease_id.clone(),
        owner_id: request.owner_id.clone(),
        generation: request.generation,
        kind,
        fencing_token: request.fencing_token,
    })
}

fn validate_deadline(
    profile: &super::AdmittedTimeProfile,
    active_generation: u64,
    deadline: &Deadline,
) -> Result<(), DeadlineLeaseError> {
    if deadline.profile_ref != profile.profile_ref {
        return Err(DeadlineLeaseError::ProfileMismatch);
    }
    if !super::valid_time_id(&deadline.subject_id) {
        return Err(DeadlineLeaseError::MalformedId {
            field: "subject-id",
            value: deadline.subject_id.clone(),
        });
    }
    ensure_generation(crate::shared::GenerationCheck {
        expected: active_generation,
        actual: deadline.generation,
    })?;
    validate_deadline_domain(deadline.target.domain())?;
    super::validate_time_value(profile, &deadline.target).map_err(DeadlineLeaseError::Arithmetic)?;
    validate_uncertainty(profile, deadline.uncertainty_ticks)
}

fn validate_lease_request(
    profile: &super::AdmittedTimeProfile,
    active_generation: u64,
    request: &LeaseRequest,
) -> Result<(), DeadlineLeaseError> {
    for (field, value) in [("lease-id", &request.lease_id), ("owner-id", &request.owner_id)] {
        if !super::valid_time_id(value) {
            return Err(DeadlineLeaseError::MalformedId {
                field,
                value: value.clone(),
            });
        }
    }
    ensure_generation(crate::shared::GenerationCheck {
        expected: active_generation,
        actual: request.generation,
    })?;
    super::validate_time_value(profile, &request.now).map_err(DeadlineLeaseError::Arithmetic)?;
    super::validate_time_value(profile, &request.expires_at).map_err(DeadlineLeaseError::Arithmetic)?;
    if request.now.domain() != request.expires_at.domain() {
        return Err(DeadlineLeaseError::DomainMismatch);
    }
    validate_deadline_domain(request.now.domain())?;
    validate_uncertainty(profile, request.uncertainty_ticks)?;
    debug_assert_eq!(request.now.domain(), request.expires_at.domain());
    debug_assert!(request.uncertainty_ticks <= profile.max_uncertainty_ticks);
    Ok(())
}

fn validate_deadline_domain(domain: super::TimeDomain) -> Result<(), DeadlineLeaseError> {
    if domain == super::TimeDomain::WallClock {
        return Err(DeadlineLeaseError::UnsupportedDeadlineDomain(domain));
    }
    Ok(())
}

fn validate_uncertainty(profile: &super::AdmittedTimeProfile, uncertainty: u64) -> Result<(), DeadlineLeaseError> {
    if uncertainty > profile.max_uncertainty_ticks {
        return Err(DeadlineLeaseError::UncertaintyLimitExceeded {
            actual: uncertainty,
            maximum: profile.max_uncertainty_ticks,
        });
    }
    Ok(())
}

struct UncertaintyWindow {
    now: u64,
    target: u64,
    uncertainty: u64,
}

fn classify_with_uncertainty(window: UncertaintyWindow) -> DeadlineStatus {
    let earliest_now = window.now.saturating_sub(window.uncertainty);
    let latest_now = window.now.saturating_add(window.uncertainty);
    if latest_now < window.target {
        DeadlineStatus::Pending
    } else if earliest_now >= window.target {
        DeadlineStatus::Expired
    } else {
        DeadlineStatus::IndeterminateWithinUncertainty
    }
}

fn classify_exclusive_lease(request: &LeaseRequest) -> LeaseDecisionKind {
    if request.consistency != LeaseConsistency::FencedExclusive || request.fencing_token.is_none() {
        return LeaseDecisionKind::DeniedWithoutFencing;
    }
    let token = request.fencing_token.unwrap_or_default();
    if request.previous_fencing_token.is_some_and(|previous| token <= previous) {
        return LeaseDecisionKind::DeniedStaleFencingToken;
    }
    LeaseDecisionKind::ExclusiveActionAllowed
}

/// Renewal must match consistency: local denies tokens; fenced requires token >= previous.
fn classify_lease_renewal(request: &LeaseRequest) -> LeaseDecisionKind {
    match request.consistency {
        LeaseConsistency::LocalObservationOnly => {
            if request.fencing_token.is_some() || request.previous_fencing_token.is_some() {
                LeaseDecisionKind::DeniedWithoutFencing
            } else {
                LeaseDecisionKind::RenewalAllowed
            }
        }
        LeaseConsistency::FencedExclusive => {
            let (Some(token), Some(previous)) = (request.fencing_token, request.previous_fencing_token) else {
                return LeaseDecisionKind::DeniedWithoutFencing;
            };
            if token < previous {
                LeaseDecisionKind::DeniedStaleFencingToken
            } else {
                LeaseDecisionKind::RenewalAllowed
            }
        }
    }
}

fn ensure_generation(check: crate::shared::GenerationCheck) -> Result<(), DeadlineLeaseError> {
    if check.actual == 0 {
        return Err(DeadlineLeaseError::ZeroGeneration);
    }
    if check.expected != check.actual {
        return Err(DeadlineLeaseError::StaleGeneration {
            expected: check.expected,
            actual: check.actual,
        });
    }
    Ok(())
}

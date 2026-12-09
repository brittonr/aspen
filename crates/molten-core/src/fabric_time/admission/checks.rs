use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn validate_identity(
    descriptor: &super::TimeProfileDescriptor,
    issues: &mut impl VecSink<super::TimeProfileIssue>,
) {
    if !super::super::valid_time_id(&descriptor.profile_id) {
        issues.push_item(super::TimeProfileIssue::MalformedId {
            field: "profile-id",
            value: descriptor.profile_id.clone(),
        });
    }
    if !super::super::valid_time_ref(&descriptor.profile_ref) {
        issues.push_item(super::TimeProfileIssue::MalformedRef {
            field: "profile-ref",
            value: descriptor.profile_ref.clone(),
        });
    }
}

pub(super) fn validate_domains(
    descriptor: &super::TimeProfileDescriptor,
    issues: &mut impl VecSink<super::TimeProfileIssue>,
) {
    if descriptor.supported_domains.len() > super::super::MAX_TIME_COLLECTION_ITEMS {
        issues.push_item(super::TimeProfileIssue::TooManyItems {
            field: "supported-domains",
            actual: descriptor.supported_domains.len(),
            maximum: super::super::MAX_TIME_COLLECTION_ITEMS,
        });
    }
    if super::super::has_duplicates(&descriptor.supported_domains) {
        issues.push_item(super::TimeProfileIssue::DuplicateDomain);
    }
    for domain in super::REQUIRED_TIME_DOMAINS {
        if !descriptor.supported_domains.contains(&domain) {
            issues.push_item(super::TimeProfileIssue::MissingDomain(domain));
        }
    }
}

pub(super) fn validate_limits(
    descriptor: &super::TimeProfileDescriptor,
    issues: &mut impl VecSink<super::TimeProfileIssue>,
) {
    validate_positive("max-duration-ticks", descriptor.max_duration_ticks, u64::MAX, issues);
    validate_limit("max-uncertainty-ticks", descriptor.max_uncertainty_ticks, u64::MAX, issues);
    validate_positive("max-timers", descriptor.max_timers, super::MAX_PROFILE_TIMERS, issues);
    validate_positive("max-runnables", descriptor.max_runnables, super::MAX_PROFILE_RUNNABLES, issues);
    validate_positive(
        "max-entropy-request-bytes",
        descriptor.max_entropy_request_bytes,
        super::MAX_PROFILE_ENTROPY_REQUEST_BYTES,
        issues,
    );
    validate_positive(
        "max-entropy-total-bytes",
        descriptor.max_entropy_total_bytes,
        super::MAX_PROFILE_ENTROPY_TOTAL_BYTES,
        issues,
    );
    validate_positive(
        "max-scheduler-concurrency",
        descriptor.max_scheduler_concurrency,
        super::MAX_PROFILE_CONCURRENCY,
        issues,
    );
    validate_positive(
        "max-scheduler-queue-depth",
        descriptor.max_scheduler_queue_depth,
        super::MAX_PROFILE_QUEUE_DEPTH,
        issues,
    );
    if let Some(bound) = descriptor.fairness_bound_turns {
        validate_positive("fairness-bound-turns", bound, super::MAX_PROFILE_FAIRNESS_TURNS, issues);
    }
    validate_limit_relation(
        "max-entropy-request-bytes",
        descriptor.max_entropy_request_bytes,
        "max-entropy-total-bytes",
        descriptor.max_entropy_total_bytes,
        issues,
    );
    validate_limit_relation(
        "max-scheduler-concurrency",
        descriptor.max_scheduler_concurrency,
        "max-runnables",
        descriptor.max_runnables,
        issues,
    );
    validate_limit_relation(
        "max-scheduler-queue-depth",
        descriptor.max_scheduler_queue_depth,
        "max-runnables",
        descriptor.max_runnables,
        issues,
    );
}

pub(super) fn validate_non_claims(
    descriptor: &super::TimeProfileDescriptor,
    issues: &mut impl VecSink<super::TimeProfileIssue>,
) {
    if descriptor.non_claims.len() > super::super::MAX_TIME_COLLECTION_ITEMS {
        issues.push_item(super::TimeProfileIssue::TooManyItems {
            field: "non-claims",
            actual: descriptor.non_claims.len(),
            maximum: super::super::MAX_TIME_COLLECTION_ITEMS,
        });
    }
    if super::super::has_duplicates(&descriptor.non_claims) {
        issues.push_item(super::TimeProfileIssue::DuplicateNonClaim);
    }
    for non_claim in super::super::REQUIRED_TIME_NON_CLAIMS {
        if !descriptor.non_claims.contains(&non_claim) {
            issues.push_item(super::TimeProfileIssue::MissingNonClaim(non_claim));
        }
    }
}

fn validate_limit_relation(
    smaller: &'static str,
    smaller_value: u64,
    larger: &'static str,
    larger_value: u64,
    issues: &mut impl VecSink<super::TimeProfileIssue>,
) {
    if smaller_value > larger_value {
        issues.push_item(super::TimeProfileIssue::InconsistentLimits { smaller, larger });
    }
}

fn validate_positive(
    field: &'static str,
    actual: u64,
    maximum: u64,
    issues: &mut impl VecSink<super::TimeProfileIssue>,
) {
    if actual == 0 {
        issues.push_item(super::TimeProfileIssue::ZeroLimit(field));
    }
    validate_limit(field, actual, maximum, issues);
}

fn validate_limit(field: &'static str, actual: u64, maximum: u64, issues: &mut impl VecSink<super::TimeProfileIssue>) {
    if actual > maximum {
        issues.push_item(super::TimeProfileIssue::HardLimitExceeded { field, actual, maximum });
    }
}

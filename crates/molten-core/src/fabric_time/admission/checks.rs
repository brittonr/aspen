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
    validate_limit(
        "max-uncertainty-ticks",
        crate::shared::U64Bound {
            actual: descriptor.max_uncertainty_ticks,
            maximum: u64::MAX,
        },
        issues,
    );
    validate_positive_limits(descriptor, issues);
    validate_fairness_bound(descriptor, issues);
    validate_limit_relations(descriptor, issues);
}

fn validate_fairness_bound(
    descriptor: &super::TimeProfileDescriptor,
    issues: &mut impl VecSink<super::TimeProfileIssue>,
) {
    if let Some(bound) = descriptor.fairness_bound_turns {
        validate_positive(
            "fairness-bound-turns",
            crate::shared::U64Bound {
                actual: bound,
                maximum: super::MAX_PROFILE_FAIRNESS_TURNS,
            },
            issues,
        );
    }
}

fn validate_positive_limits(
    descriptor: &super::TimeProfileDescriptor,
    issues: &mut impl VecSink<super::TimeProfileIssue>,
) {
    for (field, actual, maximum) in [
        ("max-duration-ticks", descriptor.max_span_ticks, u64::MAX),
        ("max-timers", descriptor.max_timers, super::MAX_PROFILE_TIMERS),
        ("max-runnables", descriptor.max_runnables, super::MAX_PROFILE_RUNNABLES),
        (
            "max-entropy-request-bytes",
            descriptor.max_entropy_request_bytes,
            super::MAX_PROFILE_ENTROPY_REQUEST_BYTES,
        ),
        (
            "max-entropy-total-bytes",
            descriptor.max_entropy_total_bytes,
            super::MAX_PROFILE_ENTROPY_TOTAL_BYTES,
        ),
        ("max-scheduler-concurrency", descriptor.max_scheduler_concurrency, super::MAX_PROFILE_CONCURRENCY),
        ("max-scheduler-queue-depth", descriptor.max_scheduler_queue_depth, super::MAX_PROFILE_QUEUE_DEPTH),
    ] {
        validate_positive(field, crate::shared::U64Bound { actual, maximum }, issues);
    }
}

fn validate_limit_relations(
    descriptor: &super::TimeProfileDescriptor,
    issues: &mut impl VecSink<super::TimeProfileIssue>,
) {
    validate_limit_relation(
        LimitRelation {
            smaller: "max-entropy-request-bytes",
            smaller_value: descriptor.max_entropy_request_bytes,
            larger: "max-entropy-total-bytes",
            larger_value: descriptor.max_entropy_total_bytes,
        },
        issues,
    );
    validate_scheduler_concurrency_relation(descriptor, issues);
    validate_scheduler_queue_relation(descriptor, issues);
}

fn validate_scheduler_concurrency_relation(
    descriptor: &super::TimeProfileDescriptor,
    issues: &mut impl VecSink<super::TimeProfileIssue>,
) {
    validate_limit_relation(
        LimitRelation {
            smaller: "max-scheduler-concurrency",
            smaller_value: descriptor.max_scheduler_concurrency,
            larger: "max-runnables",
            larger_value: descriptor.max_runnables,
        },
        issues,
    );
}

fn validate_scheduler_queue_relation(
    descriptor: &super::TimeProfileDescriptor,
    issues: &mut impl VecSink<super::TimeProfileIssue>,
) {
    validate_limit_relation(
        LimitRelation {
            smaller: "max-scheduler-queue-depth",
            smaller_value: descriptor.max_scheduler_queue_depth,
            larger: "max-runnables",
            larger_value: descriptor.max_runnables,
        },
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

struct LimitRelation {
    smaller: &'static str,
    smaller_value: u64,
    larger: &'static str,
    larger_value: u64,
}

fn validate_limit_relation(relation: LimitRelation, issues: &mut impl VecSink<super::TimeProfileIssue>) {
    if relation.smaller_value > relation.larger_value {
        issues.push_item(super::TimeProfileIssue::InconsistentLimits {
            smaller: relation.smaller,
            larger: relation.larger,
        });
    }
}

fn validate_positive(
    field: &'static str,
    bound: crate::shared::U64Bound,
    issues: &mut impl VecSink<super::TimeProfileIssue>,
) {
    if bound.actual == 0 {
        issues.push_item(super::TimeProfileIssue::ZeroLimit(field));
    }
    validate_limit(field, bound, issues);
}

fn validate_limit(
    field: &'static str,
    bound: crate::shared::U64Bound,
    issues: &mut impl VecSink<super::TimeProfileIssue>,
) {
    if bound.actual > bound.maximum {
        issues.push_item(super::TimeProfileIssue::HardLimitExceeded {
            field,
            actual: bound.actual,
            maximum: bound.maximum,
        });
    }
}

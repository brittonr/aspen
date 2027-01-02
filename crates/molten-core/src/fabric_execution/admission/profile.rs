use super::support::*;
use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn validate_spec_shape(descriptor: &RunnerSpecDescriptor, issues: &mut Vec<RunnerIntakeIssue>) {
    let before = issues.len();
    if descriptor.schema != EXECUTION_PROFILE_SCHEMA {
        issues.push(RunnerIntakeIssue::SchemaMismatch {
            field: "profile-schema",
            actual: descriptor.schema.clone(),
            expected: EXECUTION_PROFILE_SCHEMA,
        });
    }
    validate_token(crate::shared::FieldTag("profile-id"), &descriptor.profile_id, issues);
    validate_ref(crate::shared::FieldTag("profile-ref"), &descriptor.profile_ref, issues);
    validate_refs("conformance-ref", &descriptor.conformance_refs, issues);
    if descriptor.conformance_refs.is_empty() {
        issues.push(RunnerIntakeIssue::EmptyField("conformance-refs"));
    }
    if crate::shared::has_duplicates(&descriptor.conformance_refs) {
        issues.push(RunnerIntakeIssue::DuplicateValue("conformance-refs"));
    }
    if descriptor.supported_termination_scopes.is_empty() {
        issues.push(RunnerIntakeIssue::EmptyField("supported-termination-scopes"));
    }
    if crate::shared::has_duplicates(&descriptor.supported_termination_scopes) {
        issues.push(RunnerIntakeIssue::DuplicateValue("supported-termination-scopes"));
    }
    if descriptor.platform == RunnerPlatform::DirectChildOnly
        && descriptor.supported_termination_scopes.contains(&RunnerTerminationScope::ProcessGroup)
    {
        issues.push(RunnerIntakeIssue::PlatformTerminationMismatch);
    }
    debug_assert!(issues.len() >= before);
    debug_assert!(issues.len() > before || !descriptor.conformance_refs.is_empty());
}

pub(super) fn validate_component_pin(descriptor: &RunnerSpecDescriptor, issues: &mut Vec<RunnerIntakeIssue>) {
    let is_exact_pin = descriptor.component_repository == BOUNDED_EXEC_REPOSITORY
        && descriptor.component_revision == BOUNDED_EXEC_REVISION
        && descriptor.component_license == BOUNDED_EXEC_LICENSE
        && descriptor.component_package == BOUNDED_EXEC_PACKAGE;
    if !is_exact_pin {
        issues.push(RunnerIntakeIssue::ComponentSourceMismatch);
    }
}

pub(super) fn validate_spec_bounds(descriptor: &RunnerSpecDescriptor, issues: &mut Vec<RunnerIntakeIssue>) {
    let before = issues.len();
    for (field, bound) in [
        ("max-timeout-ms", descriptor.max_timeout_ms),
        ("max-stdin-bytes", descriptor.max_stdin_bytes),
        ("max-stdout-bytes", descriptor.max_stdout_bytes),
        ("max-stderr-bytes", descriptor.max_stderr_bytes),
        ("max-poll-interval-ms", descriptor.max_poll_interval_ms),
        ("max-teardown-timeout-ms", descriptor.max_teardown_timeout_ms),
        ("max-concurrency-units", descriptor.max_concurrency_units),
        ("max-queue-units", descriptor.max_queue_units),
    ] {
        if bound == 0 {
            issues.push(RunnerIntakeIssue::ZeroBound(field));
        }
    }
    for (field, bound) in [
        ("max-arguments", descriptor.max_arguments),
        ("max-argument-bytes", descriptor.max_argument_bytes),
        ("max-environment-entries", descriptor.max_environment_entries),
        ("max-environment-name-bytes", descriptor.max_environment_name_bytes),
        ("max-environment-value-bytes", descriptor.max_environment_value_bytes),
    ] {
        if bound == 0 {
            issues.push(RunnerIntakeIssue::ZeroBound(field));
        }
    }
    if descriptor.max_poll_interval_ms > descriptor.max_timeout_ms {
        issues.push(RunnerIntakeIssue::PollIntervalExceedsTimeout);
    }
    debug_assert!(issues.len() >= before);
    debug_assert!(issues.len() > before || descriptor.max_poll_interval_ms <= descriptor.max_timeout_ms);
}

pub(super) fn validate_spec_non_claims(descriptor: &RunnerSpecDescriptor, issues: &mut Vec<RunnerIntakeIssue>) {
    if crate::shared::has_duplicates(&descriptor.non_claims) {
        issues.push(RunnerIntakeIssue::DuplicateValue("execution-non-claims"));
    }
    for required in REQUIRED_EXECUTION_NON_CLAIMS {
        if !descriptor.non_claims.contains(&required) {
            issues.push(RunnerIntakeIssue::MissingNonClaim(required));
        }
    }
    if crate::shared::has_duplicates(&descriptor.fabric_non_claims) {
        issues.push(RunnerIntakeIssue::DuplicateValue("fabric-non-claims"));
    }
    for required in crate::fabric::REQUIRED_FABRIC_NON_CLAIMS {
        if !descriptor.fabric_non_claims.contains(&required) {
            issues.push(RunnerIntakeIssue::MissingFabricNonClaim(required));
        }
    }
}

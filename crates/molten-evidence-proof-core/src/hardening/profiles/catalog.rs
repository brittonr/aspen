//! The reviewed semantic nextest profile rows.

use crate::hardening::model::*;
use crate::hardening::vocabulary::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const NEXTEST_COMMAND_PREFIX: &str = "cargo nextest run --profile ";

pub const PROFILE_METADATA_ARTIFACT: &str = "profile-metadata";
pub const FILTER_READBACK_ARTIFACT: &str = "filter-readback";
pub const JUNIT_ARTIFACT: &str = "junit";
pub const CANONICAL_TEST_RUN_ARTIFACT: &str = "canonical-test-run-receipt";

/// The fields of one reviewed profile row; the command surface and expected artifacts follow from
/// the profile id.
#[derive(Debug, Clone, Copy)]
pub struct ProfileRowInput<'a> {
    pub profile_id: &'a str,
    pub evidence_scope: &'a str,
    pub filter_expression: &'a str,
    pub retry_policy: &'a str,
    pub expected_junit_path: &'a str,
    pub cost_class: &'a str,
    pub caveats: &'a [&'a str],
    pub excluded_partitions: &'a [&'a str],
    pub platform_required: bool,
    pub platform_available: bool,
}

/// Every reviewed profile row: the subsystem profiles, then the platform and aggregate profiles.
pub fn reviewed_nextest_profile_rows() -> Vec<SemanticProfileInput> {
    SUBSYSTEM_ROWS
        .iter()
        .chain(PLATFORM_AND_AGGREGATE_ROWS)
        .copied()
        .map(semantic_profile_row)
        .collect()
}

pub fn semantic_profile_row(input: ProfileRowInput<'_>) -> SemanticProfileInput {
    SemanticProfileInput {
        profile_id: input.profile_id.to_owned(),
        evidence_scope: input.evidence_scope.to_owned(),
        command_surface: format!("{NEXTEST_COMMAND_PREFIX}{}", input.profile_id),
        filter_expression: input.filter_expression.to_owned(),
        retry_policy: input.retry_policy.to_owned(),
        expected_artifacts: [
            PROFILE_METADATA_ARTIFACT,
            FILTER_READBACK_ARTIFACT,
            JUNIT_ARTIFACT,
            CANONICAL_TEST_RUN_ARTIFACT,
        ]
        .iter()
        .map(|artifact| (*artifact).to_owned())
        .collect(),
        expected_junit_path: input.expected_junit_path.to_owned(),
        cost_class: input.cost_class.to_owned(),
        caveats: input.caveats.iter().map(|caveat| (*caveat).to_owned()).collect(),
        excluded_partitions: input.excluded_partitions.iter().map(|partition| (*partition).to_owned()).collect(),
        platform_required: input.platform_required,
        platform_available: input.platform_available,
    }
}

const fn deterministic(
    profile_id: &'static str,
    evidence_scope: &'static str,
    filter_expression: &'static str,
    cost_class: &'static str,
    caveats: &'static [&'static str],
) -> ProfileRowInput<'static> {
    ProfileRowInput {
        profile_id,
        evidence_scope,
        filter_expression,
        retry_policy: "zero-retry",
        expected_junit_path: "",
        cost_class,
        caveats,
        excluded_partitions: REQUIRED_DETERMINISTIC_EXCLUSIONS,
        platform_required: false,
        platform_available: true,
    }
}

/// The deterministic fast-core, harness, CLI, and distributed-simulation profile rows.
const SUBSYSTEM_ROWS: &[ProfileRowInput<'static>] = &[
    ProfileRowInput {
        expected_junit_path: "target/nextest/fast-core/junit.xml",
        ..deterministic(
            "fast-core",
            "unit",
            "package(molten) & test(/hardening|bounded|preserves|profile|receipt/) & not test(/live|vm|dogfood|soak|exploratory/)",
            "fast",
            &["deterministic profile excludes live, VM, exploratory, retry-only, and diagnostic-only tests"],
        )
    },
    ProfileRowInput {
        expected_junit_path: "target/nextest/harness/junit.xml",
        ..deterministic(
            "harness",
            "integration",
            "package(molten) & test(/harness|replay|repro|gate|receipt/) & not test(/live|vm|dogfood|soak|exploratory/)",
            "moderate",
            &["harness receipts are evidence-only and exclude live/VM diagnostics from deterministic pass evidence"],
        )
    },
    ProfileRowInput {
        expected_junit_path: "target/nextest/cli/junit.xml",
        ..deterministic(
            "cli",
            "cli",
            "package(molten) & test(/cli|cliharness|command|receipt/) & not test(/live|vm|dogfood|soak|exploratory/)",
            "moderate",
            &["CLI rendered output remains diagnostic unless bound to canonical artifacts"],
        )
    },
    ProfileRowInput {
        expected_junit_path: "target/nextest/distributed-simulation/junit.xml",
        ..deterministic(
            "distributed-simulation",
            "integration",
            "package(molten) & test(/distributed|simulation|fault|two_peer|remote/) & not test(/live|vm|dogfood|soak|exploratory/)",
            "moderate",
            &["simulation evidence covers deterministic model faults, not live transport behavior"],
        )
    },
];

/// The VM, dogfood soak, CI, deterministic aggregate, and exploratory profile rows.
const PLATFORM_AND_AGGREGATE_ROWS: &[ProfileRowInput<'static>] = &[
    ProfileRowInput {
        expected_junit_path: "target/nextest/vm-platform/junit.xml",
        excluded_partitions: &[],
        platform_required: true,
        ..deterministic("vm-platform", "vm", "package(molten) & test(/vm|nixos|platform/)", "platform", &[
            "VM evidence is platform integration evidence and availability is host-dependent",
        ])
    },
    ProfileRowInput {
        expected_junit_path: "target/nextest/dogfood-soak/junit.xml",
        excluded_partitions: &[],
        ..deterministic("dogfood-soak", "dogfood", "package(molten) & test(/dogfood|soak|release/)", "soak", &[
            "dogfood soak evidence is operator-readiness evidence only",
        ])
    },
    ProfileRowInput {
        expected_junit_path: "target/nextest/ci/junit.xml",
        excluded_partitions: &[],
        ..deterministic("ci", "integration", "package(molten)", "moderate", &[
            "CI profile aggregates evidence and does not replace subsystem receipts",
        ])
    },
    ProfileRowInput {
        expected_junit_path: "target/nextest/deterministic/junit.xml",
        ..deterministic(
            "deterministic",
            "integration",
            "package(molten) & not test(/live|vm|dogfood|soak|exploratory/)",
            "moderate",
            &["deterministic aggregate excludes non-replayable evidence partitions"],
        )
    },
    ProfileRowInput {
        expected_junit_path: "target/nextest/exploratory/junit.xml",
        retry_policy: "retry-pass",
        excluded_partitions: &[],
        ..deterministic("exploratory", "exemption", "package(molten)", "moderate", &[
            "exploratory retry success is diagnostic-only and cannot satisfy deterministic pass evidence",
        ])
    },
];

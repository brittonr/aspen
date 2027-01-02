//! Reviewed Sightglass performance profile: constants, identity, and fail-closed validation.
//!
//! The reviewed profile arrives as a decoded [`super::model::ProfileExport`]; the shell embeds the
//! generated Nickel export `config/wasm-component-performance/generated/profile.json`.

use alloc::string::ToString;

mod bounds;
mod fixtures;
mod manifest;
mod sampling;

pub use self::bounds::*;
pub use self::fixtures::*;
pub use self::manifest::*;
pub use self::sampling::*;
pub use super::identity::r#ref;
pub use super::identity::suite_ref;

/// Admits one decoded performance profile export: schema header first, then the reviewed profile.
pub fn admit_export(exported: super::model::ProfileExport) -> super::model::Result<super::model::Profile> {
    validate_export(&exported)?;
    Ok(exported.profile)
}

pub fn validate(profile: &super::model::Profile) -> super::model::Result<()> {
    let mut blockers = alloc::vec::Vec::with_capacity(16);
    blockers.extend(check_equal(FieldExpectation {
        label: "profile id",
        actual: &profile.profile_id,
        expected: PERFORMANCE_PROFILE_ID,
    }));
    if profile.evidence_role != super::model::EvidenceRole::RecordedOnly {
        blockers.push("performance profile evidence role must remain recorded-only".to_string());
    }
    for (label, actual, expected) in [
        ("component profile id", profile.component_profile_id.as_str(), PERFORMANCE_COMPONENT_PROFILE_ID),
        ("Sightglass revision", profile.sightglass.revision.as_str(), SIGHTGLASS_REVISION),
        ("Sightglass runner", profile.sightglass.runner.as_str(), SIGHTGLASS_RUNNER),
        ("Sightglass raw schema", profile.sightglass.raw_schema.as_str(), SIGHTGLASS_RAW_SCHEMA),
    ] {
        blockers.extend(check_equal(FieldExpectation {
            label,
            actual,
            expected,
        }));
    }
    if profile.phases != super::model::Phase::ALL {
        blockers.push(
            "performance profile must retain separate compilation, instantiation, and execution phases".to_string(),
        );
    }
    blockers.extend(validate_suite(&profile.fast, SuiteExpectation {
        lane: super::model::BenchmarkLane::Fast,
        suite_id: FAST_SUITE_ID,
        bundle_refs: FAST_BUNDLE_REFS,
        workload_refs: &[ACTOR_WORKLOAD_REF],
        processes: FAST_PROCESSES,
        iterations: FAST_ITERATIONS,
        max_samples: FAST_MAX_SAMPLES,
    }));
    blockers.extend(validate_suite(&profile.deep, SuiteExpectation {
        lane: super::model::BenchmarkLane::Deep,
        suite_id: DEEP_SUITE_ID,
        bundle_refs: DEEP_BUNDLE_REFS,
        workload_refs: &[ACTOR_WORKLOAD_REF, SYSTEM_EXTENSION_WORKLOAD_REF],
        processes: DEEP_PROCESSES,
        iterations: DEEP_ITERATIONS,
        max_samples: DEEP_MAX_SAMPLES,
    }));
    blockers.extend(validate_reviewed_limits(profile));
    if !profile.non_claims.iter().eq(PERFORMANCE_NON_CLAIMS) {
        blockers.push("performance profile changes the required recorded-only non-claims".to_string());
    }
    if blockers.is_empty() {
        debug_assert_eq!(profile.profile_id, PERFORMANCE_PROFILE_ID);
        debug_assert_eq!(profile.phases, super::model::Phase::ALL);
        Ok(())
    } else {
        Err(super::model::Denial::from_blockers(blockers))
    }
}

/// The comparison constants and optimization caps must equal the reviewed deterministic profile.
fn validate_reviewed_limits(profile: &super::model::Profile) -> alloc::vec::Vec<alloc::string::String> {
    let mut blockers = alloc::vec::Vec::with_capacity(16);
    let comparison = &profile.comparison;
    let has_matching_scale = comparison.parts_per_million == PARTS_PER_MILLION
        && comparison.basis_points == BASIS_POINTS
        && comparison.confidence_basis_points == CONFIDENCE_BASIS_POINTS;
    let has_matching_thresholds = comparison.practical_threshold_ppm == PRACTICAL_THRESHOLD_PPM
        && comparison.max_sample_value == MAX_SAMPLE_VALUE
        && comparison.max_sightglass_run_seconds == MAX_SIGHTGLASS_RUN_SECONDS;
    let has_matching_byte_caps = [
        (comparison.max_sightglass_output_bytes, MAX_SIGHTGLASS_OUTPUT_BYTES),
        (comparison.max_sightglass_runner_bytes, MAX_SIGHTGLASS_RUNNER_BYTES),
        (comparison.max_sightglass_engine_bytes, MAX_SIGHTGLASS_ENGINE_BYTES),
        (comparison.max_sightglass_benchmark_bytes, MAX_SIGHTGLASS_BENCHMARK_BYTES),
    ]
    .into_iter()
    .all(|(actual, expected)| actual == expected);
    if !has_matching_scale || !has_matching_thresholds || !has_matching_byte_caps {
        blockers.push("performance comparison constants differ from the reviewed deterministic profile".into());
    }
    if !super::optimization::limits_match_reviewed_caps(&profile.optimization_limits) {
        blockers.push("performance optimization limits differ from the reviewed hard caps".to_string());
    }
    if blockers.is_empty() {
        debug_assert!(has_matching_scale);
        debug_assert!(has_matching_thresholds);
    }
    blockers
}

fn validate_export(exported: &super::model::ProfileExport) -> super::model::Result<()> {
    let mut blockers = alloc::vec::Vec::with_capacity(16);
    blockers.extend(check_equal(FieldExpectation {
        label: "schema id",
        actual: &exported.schema_id,
        expected: PERFORMANCE_PROFILE_SCHEMA,
    }));
    if exported.schema_version != PERFORMANCE_PROFILE_SCHEMA_VERSION {
        blockers.push("performance profile schema version is unsupported".to_string());
    }
    blockers.extend(check_equal(FieldExpectation {
        label: "source language",
        actual: &exported.source_language,
        expected: PERFORMANCE_PROFILE_SOURCE_LANGUAGE,
    }));
    if !blockers.is_empty() {
        return Err(super::model::Denial::from_blockers(blockers));
    }
    debug_assert_eq!(exported.schema_id, PERFORMANCE_PROFILE_SCHEMA);
    debug_assert_eq!(exported.schema_version, PERFORMANCE_PROFILE_SCHEMA_VERSION);
    validate(&exported.profile)
}

struct SuiteExpectation<'a> {
    lane: super::model::BenchmarkLane,
    suite_id: &'a str,
    bundle_refs: &'a [&'a str],
    workload_refs: &'a [&'a str],
    processes: u32,
    iterations: u32,
    max_samples: u32,
}

fn validate_suite(
    suite: &super::model::BenchmarkSuite,
    expected: SuiteExpectation<'_>,
) -> alloc::vec::Vec<alloc::string::String> {
    let mut blockers = alloc::vec::Vec::with_capacity(16);
    if suite.lane != expected.lane || suite.suite_id != expected.suite_id {
        blockers.push(alloc::format!("{} performance suite identity is stale", expected.lane.as_str()));
    }
    if suite.measurement != SIGHTGLASS_MEASUREMENT || !suite.pin_to_single_core {
        blockers
            .push(alloc::format!("{} performance suite measurement posture is unsupported", expected.lane.as_str()));
    }
    let expected_bundles =
        expected.bundle_refs.iter().map(|value| (*value).to_string()).collect::<alloc::vec::Vec<_>>();
    let expected_workloads =
        expected.workload_refs.iter().map(|value| (*value).to_string()).collect::<alloc::vec::Vec<_>>();
    let has_expected_fixtures =
        suite.materialization_bundle_refs == expected_bundles && suite.workload_refs == expected_workloads;
    let has_valid_fixture_refs = suite
        .materialization_bundle_refs
        .iter()
        .chain(&suite.workload_refs)
        .all(|value| super::model::valid_content_ref(value));
    if !has_expected_fixtures || !has_valid_fixture_refs {
        blockers.push(alloc::format!(
            "{} performance suite fixture identities are stale or malformed",
            expected.lane.as_str()
        ));
    }
    let has_expected_environment = [
        (suite.host_class_ref.as_str(), HOST_CLASS_REF),
        (suite.resource_envelope_ref.as_str(), RESOURCE_ENVELOPE_REF),
        (suite.engine_cohort_ref.as_str(), ENGINE_COHORT_REF),
        (suite.engine_artifact_ref.as_str(), ENGINE_ARTIFACT_REF),
        (suite.runner_artifact_ref.as_str(), RUNNER_ARTIFACT_REF),
    ]
    .into_iter()
    .all(|(actual, expected_ref)| actual == expected_ref);
    if !has_expected_environment {
        blockers.push(alloc::format!("{} performance suite environment identity is stale", expected.lane.as_str()));
    }
    if suite.phases != super::model::Phase::ALL {
        blockers
            .push(alloc::format!("{} performance suite collapses or changes required phases", expected.lane.as_str()));
    }
    let expected_samples = suite.sampling.expected_samples_per_phase();
    let has_expected_counts =
        suite.sampling.processes == expected.processes && suite.sampling.iterations_per_process == expected.iterations;
    let has_expected_sample_bounds = expected_samples.as_ref().ok() == Some(&suite.sampling.min_samples_per_phase)
        && suite.sampling.max_samples_per_phase == expected.max_samples
        && suite.sampling.max_samples_per_phase >= suite.sampling.min_samples_per_phase;
    if !has_expected_counts || !has_expected_sample_bounds {
        blockers.push(alloc::format!("{} performance suite sampling plan is unsupported", expected.lane.as_str()));
    }
    if blockers.is_empty() {
        debug_assert!(has_expected_environment);
        debug_assert!(has_expected_counts);
    }
    blockers
}

struct FieldExpectation<'a> {
    label: &'a str,
    actual: &'a str,
    expected: &'a str,
}

fn check_equal(check: FieldExpectation<'_>) -> Option<alloc::string::String> {
    (check.actual != check.expected)
        .then(|| alloc::format!("performance profile {} must equal {}", check.label, check.expected))
}

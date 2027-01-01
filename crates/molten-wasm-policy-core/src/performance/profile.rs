//! Reviewed Sightglass performance profile: constants, identity, and fail-closed validation.
//!
//! The reviewed profile arrives as a decoded [`super::model::ProfileExport`]; the shell embeds the
//! generated Nickel export `config/wasm-component-performance/generated/profile.json`.

use alloc::string::ToString;

pub use super::identity::r#ref;
pub use super::identity::suite_ref;

pub const PERFORMANCE_PROFILE_SCHEMA: &str = "molten.wasm-component-performance-profile.v1";
pub const PERFORMANCE_PROFILE_SCHEMA_VERSION: u32 = 1;
pub const PERFORMANCE_PROFILE_SOURCE_LANGUAGE: &str = "nickel";
pub const PERFORMANCE_PROFILE_ID: &str = "molten.wasm.performance.v1";
pub const PERFORMANCE_COMPONENT_PROFILE_ID: &str = "molten.wasm.component.v1";
pub const SIGHTGLASS_REVISION: &str = "c18bbe75803a6a610f7ff3b15549c927c6e02667";
pub const SIGHTGLASS_RUNNER: &str = "sightglass-cli";
pub const SIGHTGLASS_RAW_SCHEMA: &str = "sightglass-data.measurement.v1";
pub const SIGHTGLASS_MEASUREMENT: &str = "cycles";
pub const WASMTIME_COMPONENT_COHORT: &str = "49.0.5";
pub const FAST_SUITE_ID: &str = "molten-wasm-component-fast-v1";
pub const DEEP_SUITE_ID: &str = "molten-wasm-component-deep-v1";
pub const PARTS_PER_MILLION: u64 = 1_000_000;
pub const BASIS_POINTS: u32 = 10_000;
pub const CONFIDENCE_BASIS_POINTS: u32 = 9_500;
pub const PRACTICAL_THRESHOLD_PPM: u64 = 10_000;
pub const MAX_SAMPLE_VALUE: u64 = 1_000_000_000;
pub const MAX_SIGHTGLASS_OUTPUT_BYTES: u64 = 4_194_304;
pub const MAX_SIGHTGLASS_RUNNER_BYTES: u64 = 33_554_432;
pub const MAX_SIGHTGLASS_ENGINE_BYTES: u64 = 67_108_864;
pub const MAX_SIGHTGLASS_BENCHMARK_BYTES: u64 = 16_777_216;
pub const MAX_SIGHTGLASS_RUN_SECONDS: u64 = 3_600;
pub const FAST_PROCESSES: u32 = 1;
pub const FAST_ITERATIONS: u32 = 3;
pub const FAST_MAX_SAMPLES: u32 = 3;
pub const DEEP_PROCESSES: u32 = 10;
pub const DEEP_ITERATIONS: u32 = 10;
pub const DEEP_MAX_SAMPLES: u32 = 128;
pub const MAX_OPTIMIZATION_CONCURRENCY: u32 = 16;
pub const MAX_OPTIMIZATION_QUEUE_DEPTH: u32 = 64;
pub const MAX_POOL_MEMORIES: u32 = 32;
pub const MAX_POOL_TABLES: u32 = 32;
pub const REVIEWED_OPTIMIZATION_PROFILE_IDS: &[&str] = &[
    "molten.wasm.optimization.baseline.v1",
    "molten.wasm.optimization.pooling.v1",
    "molten.wasm.optimization.cow.v1",
    "molten.wasm.optimization.instance-pre.v1",
];

pub const FAST_BUNDLE_REFS: &[&str] = &["blake3:8984e68c835ce8bd0b3af729092b98cc2c47d3a7a8f2eada28f2d23970e26884"];
pub const DEEP_BUNDLE_REFS: &[&str] = &[
    "blake3:6ea7c323251905bff8a51935567a0ce75fad233ac498530f202307c35ea9b925",
    "blake3:7393db08a46ff6733394426fa42c38c3a4be2ca11eaf8746631d0cae2fdc8a5b",
];
pub const ACTOR_WORKLOAD_REF: &str = "blake3:31e5f8b8a4579f62dde10521790a1a36905cb1900480fabb0e190f61b3f95a3b";
pub const SYSTEM_EXTENSION_WORKLOAD_REF: &str =
    "blake3:c41e25ce415096156dde58eb0057e60a3b84a6d4f1912506accc4eab1da39e26";
pub const HOST_CLASS_REF: &str = "blake3:09959b9b17ddf92cef356c835fc8bfb6020f642d7f5018b9b758f0f8e9bfa62c";
pub const RESOURCE_ENVELOPE_REF: &str = "blake3:291658cf3a3c5653c1f109b66453cef93e3f1b9e8a9bcb20d55014d2ad93ff1b";
pub const ENGINE_COHORT_REF: &str = "blake3:5295b3f4ef5ec7f4ebabff7a2e8aaa8ef585a4dda6c40226b67988c5474c09d1";
pub const ENGINE_ARTIFACT_REF: &str = "blake3:5295b3f4ef5ec7f4ebabff7a2e8aaa8ef585a4dda6c40226b67988c5474c09d1";
pub const RUNNER_ARTIFACT_REF: &str = "blake3:b06044cd1cc2067897ae836504de53e63e56b4171ec09180e08f9c4208927462";

pub const PERFORMANCE_NON_CLAIMS: &[&str] = &[
    "not-behavioral-correctness",
    "not-determinism-beyond-conformance",
    "not-authority",
    "not-security",
    "not-cross-machine-performance",
    "not-cross-runtime-ranking",
    "not-release-eligibility",
    "not-semantic-equivalence",
];

/// Admits one decoded performance profile export: schema header first, then the reviewed profile.
pub fn admit_export(exported: super::model::ProfileExport) -> super::model::Result<super::model::Profile> {
    validate_export(&exported)?;
    Ok(exported.profile)
}

pub fn validate(profile: &super::model::Profile) -> super::model::Result<()> {
    let mut blockers = alloc::vec::Vec::new();
    blockers.extend(check_equal("profile id", &profile.profile_id, PERFORMANCE_PROFILE_ID));
    if profile.evidence_role != super::model::EvidenceRole::RecordedOnly {
        blockers.push("performance profile evidence role must remain recorded-only".to_string());
    }
    blockers.extend(check_equal(
        "component profile id",
        &profile.component_profile_id,
        PERFORMANCE_COMPONENT_PROFILE_ID,
    ));
    blockers.extend(check_equal("Sightglass revision", &profile.sightglass.revision, SIGHTGLASS_REVISION));
    blockers.extend(check_equal("Sightglass runner", &profile.sightglass.runner, SIGHTGLASS_RUNNER));
    blockers.extend(check_equal("Sightglass raw schema", &profile.sightglass.raw_schema, SIGHTGLASS_RAW_SCHEMA));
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
        Ok(())
    } else {
        Err(super::model::Denial::from_blockers(blockers))
    }
}

/// The comparison constants and optimization caps must equal the reviewed deterministic profile.
fn validate_reviewed_limits(profile: &super::model::Profile) -> alloc::vec::Vec<alloc::string::String> {
    let mut blockers = alloc::vec::Vec::new();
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
    blockers
}

fn validate_export(exported: &super::model::ProfileExport) -> super::model::Result<()> {
    let mut blockers = alloc::vec::Vec::new();
    blockers.extend(check_equal("schema id", &exported.schema_id, PERFORMANCE_PROFILE_SCHEMA));
    if exported.schema_version != PERFORMANCE_PROFILE_SCHEMA_VERSION {
        blockers.push("performance profile schema version is unsupported".to_string());
    }
    blockers.extend(check_equal("source language", &exported.source_language, PERFORMANCE_PROFILE_SOURCE_LANGUAGE));
    if !blockers.is_empty() {
        return Err(super::model::Denial::from_blockers(blockers));
    }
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
    let mut blockers = alloc::vec::Vec::new();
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
    blockers
}

fn check_equal(label: &str, actual: &str, expected: &str) -> Option<alloc::string::String> {
    (actual != expected).then(|| alloc::format!("performance profile {label} must equal {expected}"))
}

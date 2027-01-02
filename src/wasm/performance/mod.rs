mod comparison;
mod evidence;
mod materialization;
mod model;
#[path = "policy/optimization.rs"]
mod optimization;
#[path = "policy/profile.rs"]
mod profile;
mod runner;

mod comparison_facade {
    pub use super::comparison::BenchmarkRunInput;
    pub use super::comparison::benchmark_ref;
    pub use super::comparison::benchmark_run_ref;
    pub use super::comparison::build_benchmark_run;
    pub use super::comparison::compare_benchmark_runs;
    pub use super::comparison::validate_benchmark_run;
    pub use super::comparison::validate_suite_instance;
}

mod evidence_facade {
    pub use super::evidence::PERFORMANCE_RECEIPT_SCHEMA;
    pub use super::evidence::Receipt;
    pub use super::evidence::ReceiptInput;
    pub use super::evidence::build_receipt;
    pub use super::evidence::receipt_summary;
    pub use super::evidence::receipt_value;
    pub use super::evidence::validate_receipt;
    pub use super::evidence::validate_receipt_against;
}

mod materialization_facade {
    pub use super::materialization::AdmittedPrecompiledComponent;
    pub use super::materialization::Bundle;
    pub use super::materialization::PERFORMANCE_MANTLE_BUNDLE_SCHEMA;
    pub use super::materialization::PRECOMPILED_ADMISSION_SCHEMA;
    pub use super::materialization::PrecompiledComponentManifest;
    pub use super::materialization::PrecompiledRuntimeExpectation;
    pub use super::materialization::WIZER_ADMISSION_SCHEMA;
    pub use super::materialization::WizerTransformManifest;
    pub use super::materialization::WizerVirtualImport;
    pub use super::materialization::admit_precompiled_component;
    pub use super::materialization::admit_wizer_artifact;
}

mod materialization_ops_facade {
    pub use super::materialization::bundle_ref;
    pub use super::materialization::verify;
}

mod model_core_facade {
    pub use super::model::ArtifactKind;
    pub use super::model::BenchmarkComparison;
    pub use super::model::BenchmarkHostFacts;
    pub use super::model::BenchmarkLane;
    pub use super::model::BenchmarkRun;
    pub use super::model::BenchmarkSuite;
    pub use super::model::CapacityDecision;
    pub use super::model::ComparisonDecision;
    pub use super::model::CompilationStrategy;
    pub use super::model::Denial;
}

mod model_types_facade {
    pub use super::model::EvidenceRole;
    pub use super::model::MaterializedArtifact;
    pub use super::model::OptimizationProfile;
    pub use super::model::Phase;
    pub use super::model::PhaseComparison;
    pub use super::model::PhaseSamples;
    pub use super::model::Profile;
    pub use super::model::RegressionClass;
    pub use super::model::Result;
    pub use super::model::Sample;
}

mod optimization_facade {
    pub use super::optimization::BASELINE_OPTIMIZATION_PROFILE_ID;
    pub use super::optimization::COW_OPTIMIZATION_PROFILE_ID;
    pub use super::optimization::ConformanceRecord;
    pub use super::optimization::INSTANCE_PRE_OPTIMIZATION_PROFILE_ID;
    pub use super::optimization::POOLING_OPTIMIZATION_PROFILE_ID;
    pub use super::optimization::admit_capacity;
    pub use super::optimization::configuration_ref;
    pub use super::optimization::conformance_record_ref;
    pub use super::optimization::profile_ref;
    pub use super::optimization::validate_conformance;
    pub use super::optimization::validate_profile;
}

mod profile_facade {
    pub use super::profile::PERFORMANCE_COMPONENT_PROFILE_ID;
    pub use super::profile::PERFORMANCE_NON_CLAIMS;
    pub use super::profile::PERFORMANCE_PROFILE_ID;
    pub use super::profile::PERFORMANCE_PROFILE_SCHEMA;
    pub use super::profile::SIGHTGLASS_REVISION;
    pub use super::profile::WASMTIME_COMPONENT_COHORT;
    pub use super::profile::r#ref;
    pub use super::profile::suite_ref;
    pub use super::profile::supported;
    pub use super::profile::validate;
}

mod runner_facade {
    pub use super::runner::SightglassProcessInvocation;
    pub use super::runner::SightglassProcessResult;
    pub use super::runner::parse_sightglass_measurements;
    pub use super::runner::run_sightglass_process;
    pub use super::runner::sightglass_arguments;
}

pub use self::comparison_facade::*;
pub use self::evidence_facade::*;
pub use self::materialization_facade::*;
pub use self::materialization_ops_facade::*;
pub use self::model_core_facade::*;
pub use self::model_types_facade::*;
pub use self::optimization_facade::*;
pub use self::profile_facade::*;
pub use self::runner_facade::*;

#[cfg(test)]
mod tests;

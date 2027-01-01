//! Typed Wasm performance profile and optimization policy vocabulary.

mod core;

pub use self::core::*;
pub use crate::refs::*;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ComparisonProfile {
    pub parts_per_million: u64,
    pub basis_points: u32,
    pub confidence_basis_points: u32,
    pub practical_threshold_ppm: u64,
    pub max_sample_value: u64,
    pub max_sightglass_output_bytes: u64,
    pub max_sightglass_runner_bytes: u64,
    pub max_sightglass_engine_bytes: u64,
    pub max_sightglass_benchmark_bytes: u64,
    pub max_sightglass_run_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OptimizationLimits {
    pub max_concurrency: u32,
    pub max_queue_depth: u32,
    pub max_pool_memories: u32,
    pub max_pool_tables: u32,
    pub reviewed_profile_ids: alloc::vec::Vec<alloc::string::String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Profile {
    pub profile_id: alloc::string::String,
    pub evidence_role: EvidenceRole,
    pub component_profile_id: alloc::string::String,
    pub sightglass: SightglassCohort,
    pub phases: alloc::vec::Vec<Phase>,
    pub fast: BenchmarkSuite,
    pub deep: BenchmarkSuite,
    pub comparison: ComparisonProfile,
    pub optimization_limits: OptimizationLimits,
    pub non_claims: alloc::vec::Vec<alloc::string::String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProfileExport {
    pub schema_id: alloc::string::String,
    pub schema_version: u32,
    pub source_language: alloc::string::String,
    pub profile: Profile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CompilationStrategy {
    Cranelift,
    Winch,
}

impl CompilationStrategy {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cranelift => "cranelift",
            Self::Winch => "winch",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptimizationProfile {
    pub profile_id: alloc::string::String,
    pub pooling_allocator: bool,
    pub copy_on_write_heap_images: bool,
    pub instance_pre: bool,
    pub compilation_strategy: CompilationStrategy,
    pub max_concurrency: u32,
    pub max_queue_depth: u32,
    pub max_pool_memories: u32,
    pub max_pool_tables: u32,
    pub deterministic_conformance_ref: alloc::string::String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CapacityDecision {
    Start,
    Backpressure,
    Deny,
}

impl CapacityDecision {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Backpressure => "backpressure",
            Self::Deny => "deny",
        }
    }
}

//! Serialized history document header, profile, bounds, and completeness records.

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckerBounds {
    pub max_operations: u64,
    pub max_states: u64,
    pub max_branches: u64,
    pub max_depth: u64,
    pub max_memo_bytes: u64,
    pub max_reductions: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub profile_id: alloc::string::String,
    pub model: alloc::string::String,
    pub independent_key_decomposition: bool,
    pub bounds: CheckerBounds,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Completeness {
    pub invocations: u64,
    pub completions: u64,
    pub pending: u64,
    pub applied_faults: u64,
    pub observed_faults: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub schema_version: u32,
    pub workload_profile: alloc::string::String,
    pub source_artifact: alloc::string::String,
    pub profile: Profile,
    pub completeness: Completeness,
    pub events: alloc::vec::Vec<super::Event>,
}

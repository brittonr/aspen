#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub const MAX_WORLD_BENCHMARK_TEXT_BYTES: usize = 256;
pub const MAX_WORLD_BENCHMARK_OPERATIONS: usize = 16;
pub const MAX_WORLD_BENCHMARK_REPETITIONS: u32 = 16;
pub const MAX_WORLD_BENCHMARK_RESULTS: usize = 256;
pub const MAX_WORLD_BENCHMARK_ADAPTERS: usize = 16;
pub const MAX_WORLD_BENCHMARK_THRESHOLDS: usize = 32;
pub const WORLD_BENCHMARK_METRIC_COUNT: usize = 12;

pub const WORLD_BENCHMARK_NON_CLAIMS: &[&str] = &[
    "finite benchmark runs do not prove asymptotic complexity",
    "benchmark observations do not prove universal performance or storage correctness",
    "opaque and logical cohorts are not semantically or performance equivalent",
    "retention metrics and deletion plans do not grant deletion authority",
    "benchmark receipts do not grant activation, dependency, extraction, or release authority",
];

pub fn perf_non_claims() -> Vec<String> {
    WORLD_BENCHMARK_NON_CLAIMS.iter().map(ToString::to_string).collect()
}

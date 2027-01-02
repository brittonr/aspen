mod analysis;
#[path = "comparison/build.rs"]
mod craft;
mod refs;

pub use self::craft::BenchmarkRunInput;
pub use self::craft::build_benchmark_run;
pub use self::craft::compare_benchmark_runs;
pub use self::craft::validate_benchmark_run;
pub use self::craft::validate_suite_instance;
pub use self::refs::benchmark_ref;
pub use self::refs::benchmark_run_ref;

const MIN_STATISTICAL_SAMPLES: usize = 2;
const NORMAL_95_MULTIPLIER_MILLI: u128 = 1_960;
const MILLI_SCALE: u128 = 1_000;
const BINARY_SEARCH_HALVING_SHIFT: u32 = 1;
